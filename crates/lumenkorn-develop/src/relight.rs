//! Neubelichtung: zusätzliche Lampen auf einem Foto.
//!
//! Ein Modell (MoGe-2, siehe `lumenkorn-ai`) schätzt einmal je Foto eine
//! Oberflächenkarte: je Pixel die Richtung der Fläche (Normale) und ihre
//! Entfernung zur Kamera. Damit trifft eine Lampe links vom Gesicht die linke
//! Wange und nicht die rechte, und ihr Licht nimmt mit der Entfernung ab
//! (quadratisch, wie in echt) – der Hintergrund bekommt kaum etwas ab.
//!
//! Gerechnet wird im linearen, szenenbezogenen Bereich direkt nach
//! Weißabgleich und Belichtung, wo sich Licht wie in echt addiert:
//!
//! ```text
//! aus = ein · (Umgebung + Ausgleich · Σ Farbe · Stärke · Lambert · Abfall)
//! ```
//!
//! Die Albedo (Eigenfarbe) ist unbekannt; das Foto selbst steht für sie. Damit
//! eine Lampe auch Schatten aufhellt, die vorher kaum Licht bekamen, trägt die
//! Karte einen Ausgleich: wie viel dunkler die Umgebung eines Pixels als das
//! Bild im Mittel beleuchtet war (gedämpft, 0,5…2).
//!
//! Kamerakoordinaten: x nach rechts, y nach unten, z vom Betrachter weg (wie
//! MoGe). Normalen sichtbarer Flächen zeigen zur Kamera (z < 0).
//!
//! Schlagschatten (je Lampe abschaltbar) rechnet [`shadows`] einmal je Karte
//! und Lampe auf der CPU; CPU und GPU lesen dann dasselbe Feld.

mod shadows;

pub use shadows::{SHADOW_EDGE, field_size};

use crate::params::{Light, Relight};
use std::sync::Arc;

/// Weiter weg als alles Gemessene: Himmel und ungültige Stellen. Dort kommt
/// kein Licht der Lampen an.
pub const FAR: f32 = 1.0e4;
/// Nächste darstellbare Entfernung in der Datei (m)
const Z_MIN: f32 = 0.01;
/// Ausgleich in der Datei: 2^−2 … 2^2
const COMP_LOG2: f32 = 2.0;
/// Höchstens so viel heller als am Ziel (sehr nahe an der Lampe)
pub(crate) const FALLOFF_MAX: f32 = 4.0;
/// Größte Kante einer Oberflächenkarte (Schutz beim Lesen)
pub const MAX_EDGE: usize = 4096;
/// Werte je Lampe für CPU und GPU: Lage (xyz), Abstand² zum Ziel, Farbe·Stärke
/// (rgb), Weichheit, Nummer des Schattenfelds (−1 = ohne Schatten)
pub(crate) const LIGHT_FLOATS: usize = 9;

/// Oberflächenkarte: je Texel Normale (oktaedrisch, siehe [`oct_encode`]),
/// Entfernung in m und Ausgleich.
#[derive(Debug, Clone, PartialEq)]
pub struct GeoMap {
    pub width: usize,
    pub height: usize,
    pub texels: Vec<[f32; 4]>,
}

/// Normale (zur Kamera, z ≤ 0) → zwei Zahlen in −1…1. Oktaedrisch mit der
/// Falte auf der abgewandten Seite: Für sichtbare Flächen lässt sich so
/// bilinear mischen, ohne über die Falte zu springen.
pub fn oct_encode(n: [f32; 3]) -> [f32; 2] {
    let v = [n[0], n[1], -n[2]];
    let s = v[0].abs() + v[1].abs() + v[2].abs();
    if s <= 0.0 {
        return [0.0, 0.0];
    }
    let p = [v[0] / s, v[1] / s];
    if v[2] >= 0.0 {
        p
    } else {
        [
            (1.0 - p[1].abs()) * p[0].signum(),
            (1.0 - p[0].abs()) * p[1].signum(),
        ]
    }
}

/// Umkehrung von [`oct_encode`] (normiert).
pub fn oct_decode(e: [f32; 2]) -> [f32; 3] {
    let mut v = [e[0], e[1], 1.0 - e[0].abs() - e[1].abs()];
    if v[2] < 0.0 {
        let (x, y) = (v[0], v[1]);
        v[0] = (1.0 - y.abs()) * sign(x);
        v[1] = (1.0 - x.abs()) * sign(y);
    }
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / l, v[1] / l, -v[2] / l]
}

/// Vorzeichen wie WGSL `sign` bzw. `select(-1, 1, x >= 0)` im Shader
#[inline]
fn sign(x: f32) -> f32 {
    if x >= 0.0 { 1.0 } else { -1.0 }
}

impl GeoMap {
    /// Bilinear an der normierten Stelle (u, v) ∈ 0…1, Pixelmitten wie im Shader.
    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (w, h) = (self.width, self.height);
        let fx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let a = self.texels[y0 * w + x0];
        let b = self.texels[y0 * w + x1];
        let c = self.texels[y1 * w + x0];
        let d = self.texels[y1 * w + x1];
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * tx;
            let bottom = c[k] + (d[k] - c[k]) * tx;
            top + (bottom - top) * ty
        })
    }

    /// Entfernung am Ziel einer Lampe: Median der nächsten 5×5 Texel – ein
    /// Ziel knapp neben einer Kante soll nicht halb im Hintergrund stehen.
    fn depth_at(&self, u: f32, v: f32) -> f32 {
        let (w, h) = (self.width as isize, self.height as isize);
        let cx = ((u * w as f32) as isize).clamp(0, w - 1);
        let cy = ((v * h as f32) as isize).clamp(0, h - 1);
        let mut z: Vec<f32> = Vec::with_capacity(25);
        for y in (cy - 2).max(0)..=(cy + 2).min(h - 1) {
            for x in (cx - 2).max(0)..=(cx + 2).min(w - 1) {
                z.push(self.texels[(y * w + x) as usize][2]);
            }
        }
        z.sort_by(f32::total_cmp);
        z[z.len() / 2]
    }

    /// Als 16-Bit-RGBA (PNG): Normale, Entfernung (logarithmisch, 0 = weit
    /// weg) und Ausgleich (logarithmisch).
    pub fn encode(&self) -> image::ImageBuffer<image::Rgba<u16>, Vec<u16>> {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        let (lz0, lz1) = (Z_MIN.ln(), FAR.ln());
        image::ImageBuffer::from_fn(self.width as u32, self.height as u32, |x, y| {
            let t = self.texels[y as usize * self.width + x as usize];
            let z = if t[2] >= FAR || !t[2].is_finite() {
                0
            } else {
                1 + ((t[2].max(Z_MIN).ln() - lz0) / (lz1 - lz0) * 65534.0).round() as u16
            };
            let comp = (t[3].max(1e-6).log2() + COMP_LOG2) / (2.0 * COMP_LOG2);
            image::Rgba([q(t[0] * 0.5 + 0.5), q(t[1] * 0.5 + 0.5), z, q(comp)])
        })
    }

    /// Umkehrung von [`encode`](Self::encode). `None` bei leerem oder zu
    /// großem Bild.
    pub fn decode(img: &image::ImageBuffer<image::Rgba<u16>, Vec<u16>>) -> Option<Self> {
        let (w, h) = (img.width() as usize, img.height() as usize);
        if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE {
            return None;
        }
        let (lz0, lz1) = (Z_MIN.ln(), FAR.ln());
        let f = |v: u16| v as f32 / 65535.0;
        let texels = img
            .pixels()
            .map(|p| {
                let [nx, ny, z, c] = p.0;
                let z = if z == 0 {
                    FAR
                } else {
                    (lz0 + (z - 1) as f32 / 65534.0 * (lz1 - lz0)).exp()
                };
                let comp = 2f32.powf(f(c) * 2.0 * COMP_LOG2 - COMP_LOG2);
                [f(nx) * 2.0 - 1.0, f(ny) * 2.0 - 1.0, z, comp]
            })
            .collect();
        Some(Self {
            width: w,
            height: h,
            texels,
        })
    }
}

/// Lampen für ein Bild der Größe w×h vorbereitet (CPU und GPU).
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    /// Faktor des vorhandenen Lichts
    pub ambient: f32,
    /// Brennweite (lange Kante = 1)
    pub focal: f32,
    /// Bildseiten relativ zur langen Kante
    pub aspect: [f32; 2],
    /// Je Lampe [`LIGHT_FLOATS`] Werte
    pub lights: Vec<f32>,
    /// Sichtbarkeit je Lampe mit Schatten (0…1), jedes Feld
    /// `shadow_size[0]`×`shadow_size[1]` über das ganze Bild
    pub shadows: Vec<Arc<Vec<f32>>>,
    pub shadow_size: [usize; 2],
}

/// Punkt im Raum zur normierten Bildstelle (u, v) in Entfernung `z`.
#[inline]
fn point(u: f32, v: f32, z: f32, focal: f32, aspect: [f32; 2]) -> [f32; 3] {
    [
        (u - 0.5) * aspect[0] / focal * z,
        (v - 0.5) * aspect[1] / focal * z,
        z,
    ]
}

/// Verwirft die zwischengespeicherten Schatten.
pub(crate) fn release_cache() {
    shadows::release_cache();
}

/// Farbe einer Lampe bei `kelvin` in einem für 5500 K abgeglichenen Bild,
/// Helligkeit 1.
pub fn light_color(kelvin: f32) -> [f32; 3] {
    let m = crate::wb::kelvin_multipliers(5500.0, kelvin);
    let c = m.map(|v| 1.0 / v.max(1e-6));
    let y = crate::color::luma(c).max(1e-6);
    c.map(|v| v / y)
}

/// Farbe einer Lampe mit Farbfolie `rgb` (sRGB 0…255) in linearem sRGB:
/// Weiß gibt 1 wie [`light_color`] bei 5500 K, kräftige Farben entsprechend
/// weniger Licht.
pub fn rgb_light_color(rgb: [f32; 3]) -> [f32; 3] {
    rgb.map(|v| crate::color::srgb_to_linear((v / 255.0).clamp(0.0, 1.0)))
}

/// Seitenverhältnis (lange Kante = 1) eines w×h-Bildes
fn aspect_of(w: usize, h: usize) -> [f32; 2] {
    let long = w.max(h) as f32;
    [w as f32 / long, h as f32 / long]
}

/// Lage der Lampe im Raum und ihr Abstand² zum Ziel.
fn place(l: &Light, map: &GeoMap, focal: f32, aspect: [f32; 2]) -> ([f32; 3], f32) {
    // Ziel im Himmel: Lampe in endlicher Entfernung halten
    let zt = map.depth_at(l.target_x, l.target_y).min(100.0);
    let pt = point(l.target_x, l.target_y, zt, focal, aspect);
    // Nicht hinter die Kamera
    let zl = (zt - l.distance).max(0.05);
    let pl = point(l.x, l.y, zl, focal, aspect);
    let d = [0, 1, 2].map(|k| pl[k] - pt[k]);
    (pl, (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).max(1e-4))
}

/// Bereitet die Lampen vor. `None`, wenn nichts wirkt. Fehlende Schatten
/// werden dabei berechnet (siehe [`shadows`]), das dauert je Lampe ~0,1 s.
pub fn setup(r: &Relight, map: &Arc<GeoMap>, w: usize, h: usize) -> Option<Setup> {
    if !r.is_active() || w == 0 || h == 0 {
        return None;
    }
    let aspect = aspect_of(w, h);
    let focal = r.focal;
    let (sw, sh) = field_size(map);
    let mut lights = Vec::new();
    let mut shadows = Vec::new();
    for l in r.lights.iter().filter(|l| l.enabled) {
        let (pl, refd2) = place(l, map, focal, aspect);
        let slot = if l.shadows {
            // In den Maßen der Karte: Der Schatten hängt so nicht von der
            // Größe des Bildes ab (Vorschau, Export)
            let (pm, d2) = place(l, map, focal, aspect_of(map.width, map.height));
            let radius = shadows::lamp_radius(l.softness, d2.sqrt());
            shadows.push(shadows::visibility(map, focal, pm, radius));
            (shadows.len() - 1) as f32
        } else {
            -1.0
        };
        let power = 2f32.powf(l.power);
        let base = if l.use_rgb {
            rgb_light_color(l.rgb)
        } else {
            light_color(l.kelvin)
        };
        let c = base.map(|v| v * power);
        lights.extend_from_slice(&[
            pl[0],
            pl[1],
            pl[2],
            refd2,
            c[0],
            c[1],
            c[2],
            l.softness / 100.0,
            slot,
        ]);
    }
    Some(Setup {
        ambient: 2f32.powf(r.ambient),
        focal,
        aspect,
        lights,
        shadows,
        shadow_size: [sw, sh],
    })
}

/// Faktor je Kanal für das Pixel (x, y) eines w×h-Bildes.
#[inline]
pub fn gain(s: &Setup, map: &GeoMap, x: usize, y: usize, w: usize, h: usize) -> [f32; 3] {
    let u = (x as f32 + 0.5) / w as f32;
    let v = (y as f32 + 0.5) / h as f32;
    let t = map.sample(u, v);
    let n = oct_decode([t[0], t[1]]);
    let p = point(u, v, t[2], s.focal, s.aspect);
    let mut e = [0f32; 3];
    for l in s.lights.chunks_exact(LIGHT_FLOATS) {
        let d = [l[0] - p[0], l[1] - p[1], l[2] - p[2]];
        let d2 = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).max(1e-6);
        let ndl = (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) / d2.sqrt();
        let wrap = l[7];
        let mut k = ((ndl + wrap) / (1.0 + wrap)).clamp(0.0, 1.0) * (l[3] / d2).min(FALLOFF_MAX);
        if l[8] >= 0.0 {
            let [sw, sh] = s.shadow_size;
            k *= shadows::sample(&s.shadows[l[8] as usize], sw, sh, u, v);
        }
        e[0] += l[4] * k;
        e[1] += l[5] * k;
        e[2] += l[6] * k;
    }
    e.map(|v| s.ambient + t[3] * v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Halbkugel vor einer weit entfernten Wand: Mitte (0,5; 0,5), Radius 0,25
    /// der Bildbreite, in 2 m Entfernung.
    pub(crate) fn dome(w: usize, h: usize) -> GeoMap {
        let mut texels = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 + 0.5) / w as f32 - 0.5;
                let dy = (y as f32 + 0.5) / h as f32 - 0.5;
                let r2 = (dx * dx + dy * dy) / (0.25 * 0.25);
                let (n, z) = if r2 < 1.0 {
                    let nz = (1.0 - r2).sqrt();
                    ([dx / 0.25, dy / 0.25, -nz], 2.0 - 0.3 * nz)
                } else {
                    ([0.0, 0.0, -1.0], 20.0)
                };
                let e = oct_encode(n);
                texels.push([e[0], e[1], z, 1.0]);
            }
        }
        GeoMap {
            width: w,
            height: h,
            texels,
        }
    }

    pub(crate) fn lamp_left() -> Relight {
        Relight {
            map: Some("1-licht-1".into()),
            focal: 1.0,
            ambient: -1.0,
            lights: vec![Light {
                id: "a".into(),
                target_x: 0.5,
                target_y: 0.5,
                x: 0.1,
                y: 0.5,
                distance: 0.5,
                power: 1.0,
                softness: 20.0,
                ..Default::default()
            }],
        }
    }

    #[test]
    fn octahedral_roundtrip_for_visible_normals() {
        for n in [
            [0.0f32, 0.0, -1.0],
            [0.6, 0.0, -0.8],
            [-0.36, 0.48, -0.8],
            [0.99, 0.1, -0.1],
            [0.0, -1.0, 0.0],
        ] {
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let n = n.map(|v| v / l);
            let back = oct_decode(oct_encode(n));
            for k in 0..3 {
                assert!((back[k] - n[k]).abs() < 1e-5, "{n:?} → {back:?}");
            }
        }
    }

    #[test]
    fn png_roundtrip_keeps_depth_and_normals() {
        let map = dome(64, 48);
        let back = GeoMap::decode(&map.encode()).unwrap();
        for (a, b) in map.texels.iter().zip(&back.texels) {
            assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4);
            assert!((a[2] - b[2]).abs() / a[2] < 1e-3, "{} vs {}", a[2], b[2]);
            assert!((a[3] - b[3]).abs() < 1e-3);
        }
        let far = GeoMap {
            width: 1,
            height: 1,
            texels: vec![[0.0, 0.0, FAR, 1.0]],
        };
        assert_eq!(GeoMap::decode(&far.encode()).unwrap().texels[0][2], FAR);
    }

    #[test]
    fn lamp_lights_the_facing_side_and_spares_the_background() {
        let map = Arc::new(dome(200, 200));
        let r = lamp_left();
        let s = setup(&r, &map, 400, 400).unwrap();
        let g = |x: usize, y: usize| gain(&s, &map, x, y, 400, 400)[1];
        // Linke Seite der Kugel zeigt zur Lampe, rechte weg
        let left = g(120, 200);
        let right = g(280, 200);
        assert!(left > 1.5 * right, "links {left}, rechts {right}");
        // Rechts außen nur noch das vorhandene Licht (Umgebung −1 EV)
        assert!((g(285, 200) - 0.5).abs() < 0.2, "{}", g(285, 200));
        // Die weit entfernte Wand bekommt fast nichts ab
        assert!(g(10, 10) < 0.55, "Wand {}", g(10, 10));
        // Ohne Lampen nur die Umgebung
        let mut off = r.clone();
        off.lights[0].enabled = false;
        let s = setup(&off, &map, 400, 400).unwrap();
        assert_eq!(gain(&s, &map, 200, 200, 400, 400), [0.5; 3]);
    }

    #[test]
    fn lamp_behind_lights_only_the_rim() {
        let map = Arc::new(dome(200, 200));
        let mut r = lamp_left();
        // Hinten links
        r.lights[0].x = 0.0;
        r.lights[0].y = 0.5;
        r.lights[0].distance = -1.0;
        r.lights[0].softness = 0.0;
        let s = setup(&r, &map, 200, 200).unwrap();
        let g = |x: usize, y: usize| gain(&s, &map, x, y, 200, 200)[0];
        // Mitte der Kugel zeigt zur Kamera, weg von der Lampe dahinter
        assert!((g(100, 100) - 0.5).abs() < 1e-3, "{}", g(100, 100));
        // Am linken Rand steht die Fläche quer und fängt Licht, rechts nicht
        assert!(g(51, 100) > 0.6, "{}", g(51, 100));
        assert!((g(149, 100) - 0.5).abs() < 1e-3, "{}", g(149, 100));
    }

    #[test]
    fn warm_lamp_is_reddish_at_equal_brightness() {
        let c = light_color(3000.0);
        assert!(c[0] > c[2] * 1.5, "{c:?}");
        assert!((crate::color::luma(c) - 1.0).abs() < 1e-4);
        let n = light_color(5500.0);
        assert!(n.iter().all(|v| (v - 1.0).abs() < 1e-3), "{n:?}");
    }

    #[test]
    fn rgb_lamp_filters_like_a_gel() {
        // Weiß wie die neutrale Lampe, reines Rot nur im Rotkanal
        assert_eq!(rgb_light_color([255.0; 3]), [1.0; 3]);
        assert_eq!(rgb_light_color([255.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
        let mid = rgb_light_color([128.0, 128.0, 128.0]);
        assert!((mid[0] - 0.2158).abs() < 1e-3, "{mid:?}");
    }

    #[test]
    fn rgb_mode_replaces_kelvin() {
        let map = Arc::new(dome(200, 200));
        let mut r = lamp_left();
        let l = &mut r.lights[0];
        (l.kelvin, l.use_rgb, l.rgb, l.shadows) = (2000.0, true, [0.0, 0.0, 255.0], false);
        let s = setup(&r, &map, 400, 400).unwrap();
        let g = gain(&s, &map, 120, 200, 400, 400);
        // Nur Blau bekommt Licht dazu, die Kelvin-Angabe zählt nicht
        assert!(g[2] > g[0] + 0.3, "{g:?}");
        assert!(
            (g[0] - 0.5).abs() < 1e-6 && (g[1] - 0.5).abs() < 1e-6,
            "{g:?}"
        );
    }
}
