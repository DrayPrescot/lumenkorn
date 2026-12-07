//! Schlagschatten der Neubelichtung.
//!
//! Je Lampe und Kartenpunkt die Frage: Kommt ihr Licht an, oder steht etwas
//! dazwischen? Die Karte kennt nur die sichtbare Vorderseite der Dinge. Der
//! Weg vom Punkt zur Lampe wird deshalb im Bild abgeschritten (dort ist 1/z
//! linear) und mit der Tiefe der Karte verglichen: Liegt eine Fläche vor dem
//! Strahl, um mehr als einen kleinen Abstand, aber weniger als die
//! angenommene Dicke eines Gegenstands, verdeckt sie die Lampe. Mehrere
//! Strahlen auf die Fläche der Lampe geben den weichen Rand (Halbschatten).
//!
//! Gerechnet wird in halber Auflösung, danach bringt ein geführter Filter das
//! Feld auf volle Größe. Führung ist die Karte selbst (Tiefe und Normale): Der
//! Schatten endet an den Kanten der Gegenstände, Flecken an dünnen Teilen
//! verschwinden, und das Ergebnis hängt nur von Karte und Lampe ab. Es wird
//! zwischengespeichert; beim Verschieben einer Lampe rechnet nur ihr Schatten
//! neu (~0,1 s für eine Karte mit 1024 px).

use super::{FAR, GeoMap, oct_decode, point};
use crate::color::smoothstep;
use rayon::prelude::*;
use std::sync::{Arc, Mutex, Weak};

/// Größte Kante eines Schattenfelds (die Karte ist meist genauso groß)
pub const SHADOW_EDGE: usize = 1024;
/// Angenommene Dicke eines Verdeckers (m): Was weiter vor dem Strahl liegt,
/// steht davor und wirft hier keinen Schatten
const THICK: f32 = 0.3;
/// Mindestabstand Strahl–Fläche relativ zur Tiefe (gegen Schatten der Fläche
/// auf sich selbst)
const BIAS: f32 = 0.003;
/// Strahlen beginnen so weit über der Fläche (entlang der Normalen, relativ
/// zur Tiefe)
const LIFT: f32 = 0.003;
/// Strahlen je Punkt bei einer ausgedehnten Lampe
const RAYS: usize = 8;
/// Höchstzahl der Schritte je Strahl
const STEPS: usize = 64;
/// Lampenradius bei Weichheit 100, relativ zum Abstand Lampe–Ziel
const RADIUS_PER_DISTANCE: f32 = 0.5;
/// Geführter Filter: Radius bei einer Feldkante von 1024 px, Kantenschwelle
const GUIDE_R: f32 = 8.0;
const GUIDE_EPS: f32 = 1e-3;
/// Gewicht der Normalen in der Führung (die Tiefe geht logarithmisch ein)
const GUIDE_NORMAL: f32 = 0.5;

/// Größe der Schattenfelder zu einer Karte.
pub fn field_size(map: &GeoMap) -> (usize, usize) {
    let long = map.width.max(map.height);
    if long <= SHADOW_EDGE {
        return (map.width, map.height);
    }
    let s = SHADOW_EDGE as f32 / long as f32;
    let side = |v: usize| ((v as f32 * s).round() as usize).clamp(1, SHADOW_EDGE);
    (side(map.width), side(map.height))
}

/// Lampenradius (m) zur Weichheit 0…100 und dem Abstand Lampe–Ziel.
pub(crate) fn lamp_radius(softness: f32, distance: f32) -> f32 {
    softness / 100.0 * RADIUS_PER_DISTANCE * distance
}

/// Bilinear an der normierten Stelle (u, v), Pixelmitten wie
/// [`GeoMap::sample`] und der Shader (`shadow_sample`).
#[inline]
pub fn sample(f: &[f32], w: usize, h: usize, u: f32, v: f32) -> f32 {
    let fx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let (a, b) = (f[y0 * w + x0], f[y0 * w + x1]);
    let (c, d) = (f[y1 * w + x0], f[y1 * w + x1]);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    top + (bottom - top) * ty
}

/// Zwischengespeicherte Schatten: Karte (schwach gehalten – solange der
/// Eintrag lebt, kann keine andere Karte an derselben Adresse entstehen),
/// Lampe (Brennweite, Lage, Radius als Bits) und Feld.
struct Entry {
    map: Weak<GeoMap>,
    key: [u32; 5],
    field: Arc<Vec<f32>>,
}

static CACHE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// Verwirft alle zwischengespeicherten Schatten.
pub(crate) fn release_cache() {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Sichtbarkeit der Lampe bei `pl` (Kamerakoordinaten der Karte) mit Radius
/// `radius` je Punkt des Schattenfelds ([`field_size`]), 0…1.
pub(crate) fn visibility(
    map: &Arc<GeoMap>,
    focal: f32,
    pl: [f32; 3],
    radius: f32,
) -> Arc<Vec<f32>> {
    let key = [
        focal.to_bits(),
        pl[0].to_bits(),
        pl[1].to_bits(),
        pl[2].to_bits(),
        radius.to_bits(),
    ];
    let same = |e: &Entry| e.key == key && std::ptr::eq(e.map.as_ptr(), Arc::as_ptr(map));
    {
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = c.iter().position(same) {
            let e = c.remove(pos);
            let f = e.field.clone();
            c.insert(0, e);
            return f;
        }
    }
    // Ohne Sperre rechnen (Rayon); zwei gleichzeitige Aufrufe rechnen
    // schlimmstenfalls doppelt
    let field = Arc::new(compute(map, focal, pl, radius));
    // Je Lampe ein Feld (bis ~4 MB): alle Lampen eines Fotos behalten, ohne
    // Sparmodus auch die eines zweiten
    let entries = if crate::low_memory() {
        crate::params::MAX_LIGHTS
    } else {
        2 * crate::params::MAX_LIGHTS
    };
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.retain(|e| e.map.strong_count() > 0 && !same(e));
    c.insert(
        0,
        Entry {
            map: Arc::downgrade(map),
            key,
            field: field.clone(),
        },
    );
    c.truncate(entries);
    field
}

/// Feste Punkte auf der Einheitsscheibe (Vogel-Spirale), einer je Strahl.
fn disk(n: usize) -> Vec<[f32; 2]> {
    if n <= 1 {
        return vec![[0.0, 0.0]];
    }
    let ga = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..n)
        .map(|i| {
            let r = ((i as f32 + 0.5) / n as f32).sqrt();
            let a = i as f32 * ga;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    v.map(|c| c / l)
}

/// Strahlen in halber Auflösung, dann geführt auf die Feldgröße.
fn compute(map: &GeoMap, focal: f32, pl: [f32; 3], radius: f32) -> Vec<f32> {
    let (fw, fh) = field_size(map);
    let (gw, gh) = (fw.div_ceil(2), fh.div_ceil(2));
    let coarse = trace(map, focal, pl, radius, gw, gh);
    let mut fine = vec![0f32; fw * fh];
    fine.par_chunks_mut(fw).enumerate().for_each(|(y, line)| {
        let v = (y as f32 + 0.5) / fh as f32;
        for (x, o) in line.iter_mut().enumerate() {
            *o = sample(&coarse, gw, gh, (x as f32 + 0.5) / fw as f32, v);
        }
    });
    // Führung: ln(Tiefe) und Normale; Himmel wie eine ferne Wand
    let same = (fw, fh) == (map.width, map.height);
    let guide = crate::ImageF32::from_fn(fw, fh, |x, y| {
        let t = if same {
            map.texels[y * fw + x]
        } else {
            map.sample((x as f32 + 0.5) / fw as f32, (y as f32 + 0.5) / fh as f32)
        };
        [
            t[2].clamp(0.01, 100.0).ln(),
            t[0] * GUIDE_NORMAL,
            t[1] * GUIDE_NORMAL,
        ]
    });
    let r = ((GUIDE_R * fw.max(fh) as f32 / SHADOW_EDGE as f32).round() as usize).max(1);
    let mut fields = vec![fine];
    crate::guided::guided(&guide, &mut fields, r, GUIDE_EPS);
    let mut out = fields.remove(0);
    for v in &mut out {
        *v = if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            1.0
        };
    }
    out
}

/// Tiefe der Karte bilinear an der Pixelstelle (x, y) der Karte.
#[inline]
fn depth_at(map: &GeoMap, x: f32, y: f32) -> f32 {
    let (w, h) = (map.width, map.height);
    let fx = (x - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (y - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let z = |x: usize, y: usize| map.texels[y * w + x][2];
    let top = z(x0, y0) + (z(x1, y0) - z(x0, y0)) * tx;
    let bottom = z(x0, y1) + (z(x1, y1) - z(x0, y1)) * tx;
    top + (bottom - top) * ty
}

/// Sichtbarkeit je Punkt eines Rasters gw×gh über der Karte (ungefiltert).
fn trace(map: &GeoMap, focal: f32, pl: [f32; 3], radius: f32, gw: usize, gh: usize) -> Vec<f32> {
    let (wf, hf) = (map.width as f32, map.height as f32);
    let long = wf.max(hf);
    let aspect = [wf / long, hf / long];
    // Bildstelle (Pixel der Karte) eines Punkts im Raum
    let project = |q: [f32; 3]| {
        [
            (0.5 + q[0] * focal / (aspect[0] * q[2])) * wf,
            (0.5 + q[1] * focal / (aspect[1] * q[2])) * hf,
        ]
    };
    let offsets = if radius > 1e-4 { disk(RAYS) } else { disk(1) };
    (0..gw * gh)
        .into_par_iter()
        .map(|i| {
            let (gx, gy) = (i % gw, i / gw);
            let (u, v) = ((gx as f32 + 0.5) / gw as f32, (gy as f32 + 0.5) / gh as f32);
            let t = map.sample(u, v);
            // Himmel und ungültige Stellen (auch NaN) bekommen volles Licht
            if t[2].is_nan() || t[2] >= 0.5 * FAR {
                return 1.0;
            }
            // Etwas über der Fläche beginnen (die Normale zeigt zur Kamera)
            let n = oct_decode([t[0], t[1]]);
            let p0 = point(u, v, t[2], focal, aspect);
            let p = [0, 1, 2].map(|k| p0[k] + n[k] * LIFT * t[2]);
            if p[2] <= 0.01 {
                return 1.0;
            }
            let start = project(p);
            // Interleaved Gradient Noise (Jimenez): fester Versatz je Punkt
            // statt Streifen gleicher Schrittweite
            let f = 0.067_110_56 * gx as f32 + 0.005_837_15 * gy as f32;
            let jitter = (52.982_918 * (f - f.floor())).fract();
            // Scheibe der Lampe senkrecht zur Richtung Punkt → Lampe
            let dir = normalize([pl[0] - p[0], pl[1] - p[1], pl[2] - p[2]]);
            let helper = if dir[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let t1 = normalize(cross(dir, helper));
            let t2 = cross(dir, t1);
            let mut vis = 0.0;
            for o in &offsets {
                let l = [0, 1, 2].map(|k| pl[k] + (t1[k] * o[0] + t2[k] * o[1]) * radius);
                vis += 1.0 - occlusion(map, p, start, l, &project, jitter);
            }
            vis / offsets.len() as f32
        })
        .collect()
}

/// Wie stark der Weg von `p` (Bildstelle `start`) zur Lampenstelle `l`
/// verdeckt ist, 0…1.
#[inline]
fn occlusion(
    map: &GeoMap,
    p: [f32; 3],
    start: [f32; 2],
    l: [f32; 3],
    project: &impl Fn([f32; 3]) -> [f32; 2],
    jitter: f32,
) -> f32 {
    if l[2] <= 0.01 {
        // Lampe hinter der Kamera: Das Bild sieht den Weg nicht
        return 0.0;
    }
    let (wf, hf) = (map.width as f32, map.height as f32);
    let end = project(l);
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len.is_nan() || len < 1.5 {
        return 0.0;
    }
    // Nur bis zum Bildrand: Dahinter weiß die Karte nichts
    let mut smax = 1.0f32;
    if dx > 0.0 {
        smax = smax.min((wf - start[0]) / dx);
    } else if dx < 0.0 {
        smax = smax.min(-start[0] / dx);
    }
    if dy > 0.0 {
        smax = smax.min((hf - start[1]) / dy);
    } else if dy < 0.0 {
        smax = smax.min(-start[1] / dy);
    }
    let s0 = 1.5 / len;
    if smax <= s0 {
        return 0.0;
    }
    let n = (len * smax).ceil().clamp(1.0, STEPS as f32) as usize;
    let mut occ = 0f32;
    for k in 1..=n {
        // Nahe am Punkt dichter (kleine Schatten wie an der Nase)
        let f = (k as f32 - 1.0 + jitter) / n as f32;
        let s = s0 + (smax - s0) * f * f;
        // Tiefe auf dem Strahl: 1/z ist im Bild linear
        let zr = 1.0 / ((1.0 - s) / p[2] + s / l[2]);
        let diff = zr - depth_at(map, start[0] + dx * s, start[1] + dy * s);
        let b = BIAS * zr;
        let o = smoothstep(b, 2.0 * b, diff) * (1.0 - smoothstep(THICK, 1.5 * THICK, diff));
        occ = occ.max(o);
        if occ >= 1.0 {
            break;
        }
    }
    occ
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relight::oct_encode;

    /// Kopfgroße Kugel (Radius 0,1 m, Mitte 1 m entfernt) vor einer Wand in 1,3 m.
    fn ball_before_wall(w: usize, h: usize) -> Arc<GeoMap> {
        let focal = 1.0;
        let mut texels = Vec::with_capacity(w * h);
        let long = w.max(h) as f32;
        for y in 0..h {
            for x in 0..w {
                // Strahl durch das Pixel
                let dx = (x as f32 + 0.5 - w as f32 / 2.0) / long / focal;
                let dy = (y as f32 + 0.5 - h as f32 / 2.0) / long / focal;
                let d = normalize([dx, dy, 1.0]);
                // Schnitt mit der Kugel
                let c = [0.0, 0.0, 1.0];
                let b = d[0] * c[0] + d[1] * c[1] + d[2] * c[2];
                let disc = b * b - (1.0 - 0.01);
                let (n, z) = if disc > 0.0 {
                    let t = b - disc.sqrt();
                    let q = d.map(|v| v * t);
                    (normalize([q[0] - c[0], q[1] - c[1], q[2] - c[2]]), q[2])
                } else {
                    ([0.0, 0.0, -1.0], 1.3)
                };
                let e = oct_encode(n);
                texels.push([e[0], e[1], z, 1.0]);
            }
        }
        Arc::new(GeoMap {
            width: w,
            height: h,
            texels,
        })
    }

    #[test]
    fn ball_casts_a_shadow_on_the_wall_away_from_the_lamp() {
        let map = ball_before_wall(160, 120);
        // Lampe links vor der Kugel, auf ihrer Höhe
        let pl = [-0.6, 0.0, 0.4];
        let v = visibility(&map, 1.0, pl, 0.03);
        let (fw, fh) = field_size(&map);
        assert_eq!((fw, fh), (160, 120));
        let at = |u: f32, vv: f32| sample(&v, fw, fh, u, vv);
        // Wand rechts neben der Kugel liegt im Schatten, links nicht
        assert!(at(0.78, 0.5) < 0.3, "rechts {}", at(0.78, 0.5));
        assert!(at(0.15, 0.5) > 0.9, "links {}", at(0.15, 0.5));
        // Oben und unten an der Wand vorbei: Licht
        assert!(at(0.78, 0.08) > 0.8, "oben {}", at(0.78, 0.08));
        // Die der Lampe zugewandte Seite der Kugel ist beleuchtet
        assert!(at(0.45, 0.5) > 0.9, "Kugel {}", at(0.45, 0.5));
        // Zweiter Aufruf: dasselbe Feld aus dem Zwischenspeicher
        assert!(Arc::ptr_eq(&v, &visibility(&map, 1.0, pl, 0.03)));
    }

    #[test]
    fn lamp_in_front_casts_no_shadow_and_sky_stays_lit() {
        let mut map = (*ball_before_wall(80, 60)).clone();
        // Obere Reihe Himmel
        for t in map.texels.iter_mut().take(80) {
            t[2] = FAR;
        }
        let map = Arc::new(map);
        // Lampe direkt an der Kamera: Sie sieht dasselbe wie das Bild
        let v = visibility(&map, 1.0, [0.0, 0.0, 0.05], 0.0);
        assert!(
            v.iter().all(|&x| x > 0.95),
            "min {}",
            v.iter().copied().fold(1.0, f32::min)
        );
    }

    #[test]
    fn large_maps_get_a_bounded_field() {
        let map = GeoMap {
            width: 4000,
            height: 3000,
            texels: vec![],
        };
        assert_eq!(field_size(&map), (1024, 768));
        let small = GeoMap {
            width: 1,
            height: 1,
            texels: vec![],
        };
        assert_eq!(field_size(&small), (1, 1));
    }
}
