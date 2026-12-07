#![allow(clippy::needless_range_loop)] // Farbkanäle: Index über drei feste Felder ist hier klarer
//! Hautretusche: Unreinheiten in der Gesichtshaut finden ([`detect`]) und
//! ausbessern ([`heal`]).
//!
//! **Finden.** Gesucht wird nur in der Gesichtshaut, die die KI liefert
//! ([`SkinRegion`], ohne Augen, Brauen, Lippen und Nasenlöcher). Auf mehreren
//! Größenstufen vergleicht eine Differenz zweier Weichzeichnungen (DoG) jede
//! Stelle mit ihrer Umgebung: dunkler (Oklab-Helligkeit) oder röter (Oklab a)
//! als ringsum. Die Schwelle richtet sich nach der Unruhe der Haut im selben
//! Foto, so bleiben Poren und Bildrauschen unberührt. Längliches (Falten,
//! Haare, Schattenkanten) fällt über die Hesse-Matrix heraus, Flächen voller
//! ähnlicher Punkte (Sommersprossen, Bartstoppeln) über die Dichte. Dunkle,
//! kaum rote Flecken mit deutlichem Kontrast gelten als Muttermal
//! ([`SpotKind::Mole`]); ob sie bleiben, entscheidet der Aufrufer.
//! Erhabene Pickel und Narben zeigen bei seitlichem Licht eine helle und eine
//! dunkle Hälfte: Liegt neben einem dunklen ein ähnlich großer heller Fleck,
//! gilt das Paar als Unebenheit ([`SpotKind::Bump`]).
//!
//! **Ausbessern.** Wie der Reparaturpinsel gängiger Programme: Für jeden
//! Bereich wird daneben eine passende Stelle gesucht (ähnliche Struktur am
//! Rand, ruhig im Inneren). Ihre feine Struktur (Poren) wird übernommen;
//! Helligkeit und Farbe gleicht eine glatte Membran an den Rand des Bereichs an
//! (Laplace-Gleichung, logarithmisch je Kanal). Das Ergebnis ist ein gewöhnlicher
//! Reparatur-Flicken ([`Patch`]) und wird wie die LaMa-Flicken eingesetzt.

use crate::color::{luma, oklab, smoothstep};
use crate::error::{Error, Result};
use crate::i18n::tr_s;
use crate::image_f32::ImageF32;
use crate::repair::{Patch, PatchPart};
use rayon::prelude::*;
use std::f32::consts::SQRT_2;
use std::sync::atomic::{AtomicBool, Ordering};

/// Gesichtshaut eines Gesichts: Ausschnitt im Foto (Pixel der vollen
/// Auflösung) und Hautanteil 0…1 je Pixel des Ausschnitts.
#[derive(Debug, Clone)]
pub struct SkinRegion {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub skin: Vec<f32>,
    /// Gesichtsgröße in Pixeln (Abstand der äußeren Augenwinkel × 2)
    pub face_size: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotKind {
    /// Pickel, Rötung, kleine Unreinheit
    Blemish,
    /// Dunkler, kaum roter Fleck mit klarem Kontrast: Muttermal, Leberfleck
    Mole,
    /// Erhabener Pickel oder Narbe: helle und dunkle Hälfte nebeneinander
    Bump,
}

/// Wie gründlich gesucht wird
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Thoroughness {
    /// Nur deutliche Stellen
    Gentle,
    #[default]
    Normal,
    /// Auch schwache Stellen und solche in unruhiger Haut; mehr Fehltreffer
    Thorough,
}

/// Eine gefundene Stelle.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    /// Mitte in Pixeln des Fotos
    pub x: f32,
    pub y: f32,
    /// Radius des auszubessernden Bereichs in Pixeln des Fotos
    pub radius: f32,
    pub kind: SpotKind,
    /// Wie deutlich: Vielfaches der Schwelle
    pub score: f32,
    /// Um so viel dunkler bzw. röter als die Umgebung (Oklab L bzw. a, bei
    /// angeglichener Belichtung)
    pub dark: f32,
    pub red: f32,
    pub yellow: f32,
    /// Wie scharf der Rand ist: Halbwerts- durch Randradius (Muttermal nahe
    /// 1, weiche Schatten deutlich weniger)
    pub sharpness: f32,
}

/// Schwellen der Suche. Längen relativ zur Gesichtsgröße.
#[derive(Debug, Clone, Copy)]
pub struct Tuning {
    /// Kleinster und größter Fleckradius
    pub r_min: f32,
    pub r_max: f32,
    /// Schwelle als Vielfaches der Unruhe der Haut (robuste Standardabweichung
    /// der DoG-Antwort)
    pub noise_k: f32,
    /// Mindestdeutlichkeit eines Flecks (Vielfaches der Schwelle)
    pub min_score: f32,
    /// Mindestkontrast in der Mitte eines Flecks, Helligkeit bzw. Rot (Oklab)
    pub min_dark: f32,
    pub min_red: f32,
    /// Gewicht des Rots gegenüber der Helligkeit
    pub red_weight: f32,
    /// Höchstes Verhältnis der Krümmungen (länglich: Falte, Haar, Kante)
    pub elongation: f32,
    /// Ab so vielen ähnlichen Punkten im Umkreis ist es Struktur, kein Fleck;
    /// ähnlich heißt mindestens `dense_ratio` mal so deutlich
    pub dense_count: usize,
    pub dense_radius: f32,
    pub dense_ratio: f32,
    /// Muttermal: mindestens so viel dunkler, höchstens so viel Rot je Dunkel
    /// und höchstens `mole_red_max` Rot (rotbraun: abheilender Pickel, Schorf)
    pub mole_dark: f32,
    pub mole_red: f32,
    pub mole_red_max: f32,
    /// Dunkle Stellen mit weniger Rot je Dunkel sind keine Unreinheit
    pub shade_red: f32,
    /// Muttermal: Mindestschärfe des Randes (Halbwerts- durch Randradius) und
    /// größter auszubessernder Radius; sonst Schatten
    pub mole_sharp: f32,
    pub mole_size: f32,
    /// Unebenheit: Mindestdeutlichkeit beider Hälften, Abstand der Hälften
    /// je Radius (von, bis) und höchste Dunkelheit der dunklen Hälfte (darüber
    /// ist es ein Fleck mit Glanzlicht, etwa ein erhabenes Muttermal)
    pub bump_min: f32,
    pub bump_dist: (f32, f32),
    pub bump_dark: f32,
    /// Höchstes Größenverhältnis der Hälften und höchstes Verhältnis der
    /// Krümmungen je Hälfte (strenger als bei Flecken: Faltenkanten)
    pub bump_ratio: f32,
    pub bump_elongation: f32,
    /// Auszubessernder Radius je Randradius des Flecks
    pub heal_scale: f32,
    /// Gesichtsgröße, auf die vor der Suche verkleinert wird
    pub work_size: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            r_min: 0.004,
            r_max: 0.015,
            noise_k: 3.5,
            min_score: 1.0,
            min_dark: 0.02,
            min_red: 0.01,
            red_weight: 1.0,
            elongation: 4.0,
            dense_count: 6,
            dense_radius: 0.08,
            dense_ratio: 0.5,
            mole_dark: 0.08,
            mole_red: 0.25,
            mole_red_max: 0.02,
            shade_red: 0.15,
            mole_sharp: 0.55,
            mole_size: 0.014,
            bump_min: 2.0,
            bump_dist: (0.8, 2.5),
            bump_dark: 0.12,
            bump_ratio: 2.0,
            bump_elongation: 3.0,
            heal_scale: 1.3,
            work_size: 1000.0,
        }
    }
}

impl Tuning {
    /// Schwellen für eine Stufe der Gründlichkeit
    pub fn for_level(level: Thoroughness) -> Self {
        let t = Self::default();
        match level {
            Thoroughness::Gentle => Self {
                min_score: 1.3,
                bump_min: 2.6,
                dense_count: 5,
                ..t
            },
            Thoroughness::Normal => t,
            Thoroughness::Thorough => Self {
                min_score: 0.8,
                bump_min: 1.4,
                dense_count: 10,
                ..t
            },
        }
    }
}

/// Kleinste Gesichtsgröße, in der gesucht wird: darunter sind Unreinheiten nur
/// wenige Pixel groß und nicht von Bildrauschen zu trennen.
pub const MIN_FACE: f32 = 120.0;

/// Größte Antwort einer DoG-Stufe (σ und √2·σ) auf einen gaußförmigen Fleck
/// mit Kontrast 1 in der Mitte, erreicht bei σ ≈ 0,84 × Fleck-σ
const DOG_PEAK: f32 = 0.17;

/// Ein Kandidat auf Stufe `level`
#[derive(Clone, Copy)]
struct Cand {
    x: usize,
    y: usize,
    level: usize,
    score: f32,
}

/// Unreinheiten in einem Gesicht finden. `img`: das Foto in voller Auflösung
/// (linear), `region`: seine Gesichtshaut.
pub fn detect(img: &ImageF32, region: &SkinRegion, t: &Tuning) -> Vec<Spot> {
    detect_traced(img, region, t, &mut |_| {})
}

/// Ein verworfener Kandidat (zum Abstimmen der Schwellen)
#[derive(Debug, Clone, Copy)]
pub struct Rejected {
    /// Mitte in Pixeln des Fotos
    pub x: f32,
    pub y: f32,
    pub score: f32,
    /// Woran er scheiterte
    pub reason: &'static str,
}

/// Wie [`detect`]; meldet zusätzlich jeden verworfenen Kandidaten.
pub fn detect_traced(
    img: &ImageF32,
    region: &SkinRegion,
    t: &Tuning,
    trace: &mut dyn FnMut(Rejected),
) -> Vec<Spot> {
    let ok = region.face_size >= MIN_FACE
        && region.width >= 8
        && region.height >= 8
        && region.x + region.width <= img.width
        && region.y + region.height <= img.height
        && region.skin.len() == region.width * region.height;
    if !ok {
        return vec![];
    }
    // Sehr große Gesichter verkleinert durchsuchen (Zeit und Speicher)
    let f = (t.work_size / region.face_size).min(1.0);
    let w = ((region.width as f32 * f).round() as usize).max(8);
    let h = ((region.height as f32 * f).round() as usize).max(8);
    let (rgb, skin) = sample_region(img, region, w, h);
    let (fx, fy) = (
        w as f32 / region.width as f32,
        h as f32 / region.height as f32,
    );
    let fs = region.face_size * fx;

    // Belichtung angleichen: Haut im Mittel bei Helligkeit 0,25
    let mut core: Vec<f32> = rgb
        .iter()
        .zip(&skin)
        .filter(|(_, s)| **s > 0.8)
        .map(|(c, _)| luma(*c))
        .collect();
    if core.len() < 200 {
        return vec![];
    }
    let mid = core.len() / 2;
    let med = *core.select_nth_unstable_by(mid, f32::total_cmp).1;
    if med <= 1e-6 || !med.is_finite() {
        return vec![];
    }
    let k = 0.25 / med;
    let lab: Vec<[f32; 3]> = rgb.par_iter().map(|c| oklab(c.map(|v| v * k))).collect();
    let m: Vec<f32> = skin.iter().map(|s| smoothstep(0.3, 0.8, *s)).collect();

    // Größenstufen: σ von r_min/√2 bis r_max/√2, eine mehr für die Umgebung
    let r_lo = (t.r_min * fs).max(1.5);
    let r_hi = (t.r_max * fs).max(r_lo * 2.0);
    let mut sigmas = Vec::new();
    let mut s = r_lo / SQRT_2;
    while s <= r_hi / SQRT_2 * 1.01 {
        sigmas.push(s);
        s *= SQRT_2;
    }
    sigmas.push(s);
    let levels = sigmas.len() - 1;

    // Normierte Weichzeichnung (nur Haut zählt)
    let lm: Vec<f32> = lab.iter().zip(&m).map(|(c, w)| c[0] * w).collect();
    let am: Vec<f32> = lab.iter().zip(&m).map(|(c, w)| c[1] * w).collect();
    let blurred: Vec<(Vec<f32>, Vec<f32>)> = sigmas
        .iter()
        .map(|&s| {
            let wsum = gauss(&m, w, h, s);
            let l = gauss(&lm, w, h, s);
            let a = gauss(&am, w, h, s);
            let norm = |v: Vec<f32>| -> Vec<f32> {
                v.into_iter()
                    .zip(&wsum)
                    .map(|(v, ws)| if *ws > 1e-3 { v / ws } else { 0.0 })
                    .collect()
            };
            (norm(l), norm(a))
        })
        .collect();

    // Antworten je Stufe: dunkler bzw. röter als die Umgebung
    let core_idx: Vec<usize> = (0..w * h).filter(|i| m[*i] > 0.95).step_by(2).collect();
    if core_idx.len() < 100 {
        return vec![];
    }
    let mut dark = Vec::with_capacity(levels);
    let mut red = Vec::with_capacity(levels);
    let mut tau = Vec::with_capacity(levels);
    for i in 0..levels {
        let d: Vec<f32> = blurred[i + 1]
            .0
            .iter()
            .zip(&blurred[i].0)
            .map(|(o, c)| o - c)
            .collect();
        let r: Vec<f32> = blurred[i]
            .1
            .iter()
            .zip(&blurred[i + 1].1)
            .map(|(c, o)| c - o)
            .collect();
        let td = (t.noise_k * robust_sigma(&d, &core_idx)).max(DOG_PEAK * t.min_dark);
        let tr = (t.noise_k * robust_sigma(&r, &core_idx)).max(DOG_PEAK * t.min_red);
        dark.push(d);
        red.push(r);
        tau.push((td, tr));
    }
    let score: Vec<Vec<f32>> = (0..levels)
        .map(|i| {
            let (td, tr) = tau[i];
            dark[i]
                .par_iter()
                .zip(&red[i])
                .map(|(d, r)| d.max(0.0) / td + t.red_weight * r.max(0.0) / tr)
                .collect()
        })
        .collect();
    // Heller als die Umgebung (Glanzlicht auf einer Erhebung)
    let bright: Vec<Vec<f32>> = (0..levels)
        .map(|i| {
            let td = tau[i].0;
            dark[i].par_iter().map(|d| (-d).max(0.0) / td).collect()
        })
        .collect();

    // Örtliche Maxima über Ort und Größe; schwache zählen nur für die Dichte
    const WEAK: f32 = 0.5;
    let cands = maxima(&score, &m, w, h, WEAK);
    let lights = maxima(&bright, &m, w, h, WEAK);

    let radius = |c: &Cand| SQRT_2 * sigmas[c.level];
    // Rund statt länglich: Krümmung der „Fleckigkeit“ auf der Stufe des
    // Kandidaten (bei Glanzlichtern der Helligkeit)
    let round_as = |c: &Cand, light: bool, e: f32| {
        let (td, tr) = tau[c.level];
        let (l, a) = &blurred[c.level];
        let field = |x: isize, y: isize| {
            let x = x.clamp(0, w as isize - 1) as usize;
            let y = y.clamp(0, h as isize - 1) as usize;
            if light {
                l[y * w + x] / td
            } else {
                -l[y * w + x] / td + t.red_weight * a[y * w + x] / tr
            }
        };
        let st = sigmas[c.level].round().max(1.0) as isize;
        let (x, y) = (c.x as isize, c.y as isize);
        let f0 = field(x, y);
        let s2 = (st * st) as f32;
        let fxx = (field(x + st, y) - 2.0 * f0 + field(x - st, y)) / s2;
        let fyy = (field(x, y + st) - 2.0 * f0 + field(x, y - st)) / s2;
        let fxy = (field(x + st, y + st) - field(x + st, y - st) - field(x - st, y + st)
            + field(x - st, y - st))
            / (4.0 * s2);
        let tr = fxx + fyy;
        let det = fxx * fyy - fxy * fxy;
        tr < 0.0 && det > 0.0 && tr * tr / det < (e + 1.0) * (e + 1.0) / e
    };
    let round = |c: &Cand| round_as(c, false, t.elongation);
    let mut reject = |c: &Cand, reason: &'static str| {
        trace(Rejected {
            x: region.x as f32 + (c.x as f32 + 0.5) / fx,
            y: region.y as f32 + (c.y as f32 + 0.5) / fy,
            score: c.score,
            reason,
        })
    };
    let mut strong: Vec<Cand> = Vec::new();
    for c in &cands {
        if c.score < t.min_score {
            reject(c, "schwach");
        } else if !round(c) {
            reject(c, "länglich");
        } else if !in_skin(&skin, w, h, (c.x, c.y), 1.5 * radius(c)) {
            // Grobe Vorprüfung; genau geprüft wird mit dem gemessenen Radius
            reject(c, "Hautrand");
        } else {
            strong.push(*c);
        }
    }

    // Dieselbe Stelle auf mehreren Stufen nur einmal (die deutlichste)
    strong.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Cand> = Vec::new();
    for c in strong {
        let r = radius(&c);
        let near = kept.iter().any(|k| {
            let d2 = (k.x as f32 - c.x as f32).powi(2) + (k.y as f32 - c.y as f32).powi(2);
            d2 < (0.8 * r.max(radius(k))).powi(2)
        });
        if near {
            reject(&c, "doppelt");
        } else {
            kept.push(c);
        }
    }

    let mut spots = Vec::new();
    let to_photo = |x: f32, y: f32| (region.x as f32 + x / fx, region.y as f32 + y / fy);
    // Unebenheiten: dunkler Fleck mit ähnlich großem Glanzlicht daneben
    let dr = t.dense_radius * fs;
    // Viele ähnlich deutliche Punkte ringsum: Stoppeln, Hautstruktur, Glanz
    let crowded = |set: &[Cand], c: &Cand| {
        set.iter()
            .filter(|o| {
                let d2 = (o.x as f32 - c.x as f32).powi(2) + (o.y as f32 - c.y as f32).powi(2);
                d2 < dr * dr && d2 > (0.8 * radius(c)).powi(2) && o.score >= t.dense_ratio * c.score
            })
            .count()
            >= t.dense_count
    };
    let bright_lobes: Vec<&Cand> = lights
        .iter()
        .filter(|b| {
            b.score >= t.bump_min
                && round_as(b, true, t.bump_elongation)
                && in_skin(&skin, w, h, (b.x, b.y), 1.5 * radius(b))
                && !crowded(&lights, b)
        })
        .collect();
    let mut paired = vec![false; kept.len()];
    let mut bumps: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (k, c) in kept.iter().enumerate() {
        if c.score < t.bump_min || !round_as(c, false, t.bump_elongation) {
            continue;
        }
        let rc = radius(c);
        let dist = |b: &Cand| {
            ((b.x as f32 - c.x as f32).powi(2) + (b.y as f32 - c.y as f32).powi(2)).sqrt()
        };
        let Some(b) = bright_lobes
            .iter()
            .filter(|b| {
                let rb = radius(b);
                let (rl, d) = (0.5 * (rb + rc), dist(b));
                rb.max(rc) <= t.bump_ratio * rb.min(rc)
                    && d >= t.bump_dist.0 * rl
                    && d <= t.bump_dist.1 * rl
            })
            .max_by(|a, b| a.score.total_cmp(&b.score))
        else {
            continue;
        };
        if crowded(&cands, c) {
            reject(c, "Unebenheit dicht");
            continue;
        }
        // Sehr dunkle Hälfte: Fleck mit Glanzlicht (erhabenes Muttermal)
        let (td, tr) = tau[c.level];
        let Some(ms) = measure(&lab, &m, w, h, (c.x, c.y), rc, (td, tr / t.red_weight)) else {
            continue;
        };
        if ms.dark >= t.bump_dark {
            continue;
        }
        let (mx, my) = (
            0.5 * (b.x + c.x) as f32 + 0.5,
            0.5 * (b.y + c.y) as f32 + 0.5,
        );
        // Beide Hälften samt Rand: halber Abstand plus der größere Teil
        let r_fix = 0.5 * dist(b) + (t.heal_scale * ms.edge + 1.0).max(radius(b));
        if !in_skin(&skin, w, h, (mx as usize, my as usize), 1.1 * r_fix) {
            reject(c, "Unebenheit am Rand");
            continue;
        }
        paired[k] = true;
        if !bumps
            .iter()
            .any(|o| (o.0 - mx).hypot(o.1 - my) < 0.8 * o.2.max(r_fix))
        {
            bumps.push((mx, my, r_fix, c.score.min(b.score)));
        }
    }
    for &(x, y, r_fix, sc) in &bumps {
        let (px, py) = to_photo(x, y);
        spots.push(Spot {
            x: px,
            y: py,
            radius: r_fix / fx,
            kind: SpotKind::Bump,
            score: sc,
            dark: 0.0,
            red: 0.0,
            yellow: 0.0,
            sharpness: 0.0,
        });
    }

    for (k, c) in kept.iter().enumerate() {
        if paired[k] {
            continue;
        }
        let (td, tr) = tau[c.level];
        let Some(ms) = measure(
            &lab,
            &m,
            w,
            h,
            (c.x, c.y),
            radius(c),
            (td, tr / t.red_weight),
        ) else {
            reject(c, "Profil");
            continue;
        };
        let (d, r) = (ms.dark, ms.red);
        // Viele ähnlich deutliche Punkte ringsum: Struktur (Sommersprossen,
        // Stoppeln, grobe Poren), kein einzelner Fleck
        let near = cands
            .iter()
            .filter(|o| {
                let d2 = (o.x as f32 - c.x as f32).powi(2) + (o.y as f32 - c.y as f32).powi(2);
                d2 < dr * dr && d2 > (0.8 * radius(c)).powi(2) && o.score >= t.dense_ratio * c.score
            })
            .count();
        if near >= t.dense_count {
            reject(c, "dicht");
            continue;
        }
        // Auszubessern: bis dort, wo kaum noch Kontrast ist, mit Zugabe
        let r_fix = (t.heal_scale * ms.edge + 1.0).max(radius(c));
        let reddish = r >= t.mole_red_max;
        let mole = d >= t.mole_dark && r <= t.mole_red * d && !reddish;
        let kind = if (reddish || r >= t.shade_red * d.max(0.0)) && !mole {
            SpotKind::Blemish
        } else if mole && ms.sharpness >= t.mole_sharp && r_fix <= t.mole_size * fs {
            SpotKind::Mole
        } else {
            // Dunkel, aber nicht rot und ohne klaren, kleinen Umriss:
            // Schatten (Grübchen, Falte, Nasenflügel), kein Fleck
            reject(c, "Schatten");
            continue;
        };
        // Ganz in der Haut (nicht an Augen, Lippen, Haaransatz)
        if !in_skin(&skin, w, h, (c.x, c.y), 1.1 * r_fix) {
            reject(c, "Haut");
            continue;
        }
        spots.push(Spot {
            x: region.x as f32 + (c.x as f32 + 0.5) / fx,
            y: region.y as f32 + (c.y as f32 + 0.5) / fy,
            radius: r_fix / fx,
            kind,
            score: c.score,
            dark: d,
            red: r,
            yellow: ms.yellow,
            sharpness: ms.sharpness,
        });
    }
    spots
}

/// Örtliche Maxima von `score` über Ort und Größenstufe, mindestens `min`
/// und in der Haut (`m`)
fn maxima(score: &[Vec<f32>], m: &[f32], w: usize, h: usize, min: f32) -> Vec<Cand> {
    let levels = score.len();
    (1..h - 1)
        .into_par_iter()
        .flat_map_iter(|y| {
            (1..w - 1).flat_map(move |x| {
                let p = y * w + x;
                (0..levels).filter_map(move |i| {
                    let v = score[i][p];
                    if v < min || m[p] < 0.9 {
                        return None;
                    }
                    for j in i.saturating_sub(1)..(i + 2).min(levels) {
                        for dy in [-1isize, 0, 1] {
                            for dx in [-1isize, 0, 1] {
                                if j == i && dx == 0 && dy == 0 {
                                    continue;
                                }
                                let q = (p as isize + dy * w as isize + dx) as usize;
                                if score[j][q] > v {
                                    return None;
                                }
                            }
                        }
                    }
                    Some(Cand {
                        x,
                        y,
                        level: i,
                        score: v,
                    })
                })
            })
        })
        .collect()
}

/// Ob der Kreis um (`cx`, `cy`) ganz im Bild und in der Haut liegt
fn in_skin(skin: &[f32], w: usize, h: usize, (cx, cy): (usize, usize), r: f32) -> bool {
    let ri = r.ceil() as isize;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            if ((dx * dx + dy * dy) as f32) > r * r {
                continue;
            }
            let (x, y) = (cx as isize + dx, cy as isize + dy);
            if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                return false;
            }
            if skin[y as usize * w + x as usize] < 0.4 {
                return false;
            }
        }
    }
    true
}

/// Gemessene Gestalt eines Flecks
struct Measure {
    /// Mitte gegen Umgebung: dunkler, röter, gelber (Oklab)
    dark: f32,
    red: f32,
    yellow: f32,
    /// Halbwertsradius durch Randradius (1 = scharfer Rand)
    sharpness: f32,
    /// Randradius: dort ist nur noch ein Fünftel des Kontrasts übrig
    edge: f32,
}

/// Radiales Profil um (`cx`, `cy`): Kontrast jedes Rings gegen die Umgebung
/// (2,5–3,5 × `r`, nur Haut), gewichtet wie bei der Suche (`tau`: Schwellen
/// für Dunkel und Rot). `None`, wenn die Mitte nicht heraussticht.
fn measure(
    lab: &[[f32; 3]],
    m: &[f32],
    w: usize,
    h: usize,
    (cx, cy): (usize, usize),
    r: f32,
    tau: (f32, f32),
) -> Option<Measure> {
    let (far_in, far_out) = (2.5 * r, 3.5 * r);
    let rings = (far_in.ceil() as usize).max(3);
    let mut ring = vec![([0f32; 3], 0f32); rings];
    let (mut far, mut fw) = ([0f32; 3], 0f32);
    let (mut mid, mut mn) = ([0f32; 3], 0f32);
    let ri = far_out.ceil() as isize;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let (x, y) = (cx as isize + dx, cy as isize + dy);
            if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                continue;
            }
            let p = y as usize * w + x as usize;
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if d <= (0.5 * r).max(1.0) {
                for k in 0..3 {
                    mid[k] += lab[p][k];
                }
                mn += 1.0;
            }
            if (d as usize) < rings {
                let g = &mut ring[d as usize];
                for k in 0..3 {
                    g.0[k] += lab[p][k] * m[p];
                }
                g.1 += m[p];
            } else if d >= far_in && d <= far_out {
                for k in 0..3 {
                    far[k] += lab[p][k] * m[p];
                }
                fw += m[p];
            }
        }
    }
    if mn == 0.0 || fw < 1.0 {
        return None;
    }
    let far = far.map(|v| v / fw);
    let mid = mid.map(|v| v / mn);
    let (td, tr) = tau;
    let level = |c: [f32; 3]| (far[0] - c[0]) / td + (c[1] - far[1]) / tr;
    let c0 = level(mid);
    if c0 <= 0.0 {
        return None;
    }
    // Erster Ring (Mitte bei k + 0,5) unter dem Anteil `f` von c0, linear
    // zwischen den Ringen
    let mut prev: Option<(f32, f32)> = None;
    let mut cross = |f: f32| -> f32 {
        prev = None;
        for (k, (sum, wt)) in ring.iter().enumerate() {
            if *wt < 0.5 {
                continue;
            }
            let v = level(sum.map(|s| s / wt));
            let at = k as f32 + 0.5;
            if v <= f * c0 {
                return match prev {
                    Some((pa, pv)) if pv > v => pa + (at - pa) * (pv - f * c0) / (pv - v),
                    _ => at,
                };
            }
            prev = Some((at, v));
        }
        rings as f32
    };
    let half = cross(0.5);
    let edge = cross(0.2);
    Some(Measure {
        dark: far[0] - mid[0],
        red: mid[1] - far[1],
        yellow: mid[2] - far[2],
        sharpness: (half / edge.max(1e-3)).min(1.0),
        edge,
    })
}

/// Robuste Standardabweichung (1,4826 × mittlere absolute Abweichung vom Median)
fn robust_sigma(v: &[f32], idx: &[usize]) -> f32 {
    let mut s: Vec<f32> = idx.iter().map(|i| v[*i]).collect();
    if s.is_empty() {
        return 0.0;
    }
    let mid = s.len() / 2;
    let med = *s.select_nth_unstable_by(mid, f32::total_cmp).1;
    for x in s.iter_mut() {
        *x = (*x - med).abs();
    }
    1.4826 * *s.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// Ausschnitt des Fotos samt Hautanteil auf `w`×`h` bringen (Flächenmittel).
fn sample_region(
    img: &ImageF32,
    region: &SkinRegion,
    w: usize,
    h: usize,
) -> (Vec<[f32; 3]>, Vec<f32>) {
    let sx = region.width as f32 / w as f32;
    let sy = region.height as f32 / h as f32;
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let x0 = ((x as f32 * sx) as usize).min(region.width - 1);
            let y0 = ((y as f32 * sy) as usize).min(region.height - 1);
            let x1 = (((x + 1) as f32 * sx).ceil() as usize).clamp(x0 + 1, region.width);
            let y1 = (((y + 1) as f32 * sy).ceil() as usize).clamp(y0 + 1, region.height);
            let mut c = [0f32; 3];
            let mut s = 0f32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let p = img.get(region.x + xx, region.y + yy);
                    for k in 0..3 {
                        c[k] += p[k];
                    }
                    s += region.skin[yy * region.width + xx];
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as f32;
            (c.map(|v| v / n), s / n)
        })
        .unzip()
}

/// Gauß-Weichzeichnung aus drei Kastenfiltern (Breiten nach Kovesi, damit
/// auch kleine σ getrennt bleiben); außerhalb gilt 0.
pub(crate) fn gauss(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let radii = box_radii(sigma);
    let mut a = v.to_vec();
    for r in radii {
        a = box_rows(&a, w, r);
    }
    let mut t = transpose(&a, w, h);
    for r in radii {
        t = box_rows(&t, h, r);
    }
    transpose(&t, h, w)
}

fn box_radii(sigma: f32) -> [usize; 3] {
    let n = 3.0;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let (wlf, s2) = (wl as f32, sigma * sigma);
    let m = ((12.0 * s2 - n * wlf * wlf - 4.0 * n * wlf - 3.0 * n) / (-4.0 * wlf - 4.0))
        .round()
        .clamp(0.0, 3.0) as usize;
    std::array::from_fn(|i| {
        let width = if i < m { wl } else { wu };
        ((width - 1) / 2) as usize
    })
}

/// Kastenfilter je Zeile (Breite 2r+1), außerhalb 0
fn box_rows(v: &[f32], w: usize, r: usize) -> Vec<f32> {
    if r == 0 {
        return v.to_vec();
    }
    let n = (2 * r + 1) as f32;
    let mut out = vec![0f32; v.len()];
    out.par_chunks_mut(w)
        .zip(v.par_chunks(w))
        .for_each(|(o, row)| {
            let mut s: f32 = row[..r.min(w)].iter().sum();
            for x in 0..w {
                if x + r < w {
                    s += row[x + r];
                }
                o[x] = s / n;
                if x >= r {
                    s -= row[x - r];
                }
            }
        });
    out
}

fn transpose(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; v.len()];
    out.par_chunks_mut(h).enumerate().for_each(|(x, col)| {
        for y in 0..h {
            col[y] = v[y * w + x];
        }
    });
    out
}

// --- Ausbessern --------------------------------------------------------------------

/// Abstand zu 0 im Logarithmus (lineare Werte nahe Schwarz)
const LOG_EPS: f32 = 1e-4;

fn lg(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| (v.max(0.0) + LOG_EPS).ln())
}

/// Ein auszubessernder Bereich: Pixel der Auswahl und das Fenster samt Rand
struct Area {
    pixels: Vec<u32>,
    /// Auswahl: x0, y0, x1, y1 (exklusiv)
    bbox: [usize; 4],
    /// Breite des weichen Übergangs und des Randes, an dem angeglichen wird
    feather: f32,
    band: f32,
    /// Fenster = Auswahl plus Übergang und Rand
    window: [usize; 4],
}

impl Area {
    fn margin(&self) -> usize {
        (self.feather + self.band).ceil() as usize + 1
    }
    fn set_window(&mut self, w: usize, h: usize) {
        let m = self.margin();
        let b = self.bbox;
        self.window = [
            b[0].saturating_sub(m),
            b[1].saturating_sub(m),
            (b[2] + m).min(w),
            (b[3] + m).min(h),
        ];
    }
}

fn overlaps(a: &[usize; 4], b: &[usize; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Zusammenhängende Bereiche der Auswahl (8er-Nachbarschaft); Bereiche, deren
/// Fenster sich berühren, werden zusammengelegt (sie gleichen sich am selben
/// Rand an).
fn areas(sel: &[bool], w: usize, h: usize) -> Vec<Area> {
    let mut seen = vec![false; sel.len()];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..sel.len() {
        if !sel[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut pixels = Vec::new();
        let mut b = [usize::MAX, usize::MAX, 0, 0];
        while let Some(p) = stack.pop() {
            pixels.push(p as u32);
            let (x, y) = (p % w, p / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let q = ny as usize * w + nx as usize;
                    if sel[q] && !seen[q] {
                        seen[q] = true;
                        stack.push(q);
                    }
                }
            }
        }
        let mut a = Area {
            pixels,
            bbox: b,
            feather: 0.0,
            band: 0.0,
            window: [0; 4],
        };
        size_area(&mut a, w, h);
        out.push(a);
    }
    // Zusammenlegen, bis sich keine Fenster mehr überschneiden
    loop {
        let mut merged = false;
        let mut i = 0;
        while i < out.len() {
            let mut j = i + 1;
            while j < out.len() {
                if overlaps(&out[i].window, &out[j].window) {
                    let b = out.swap_remove(j);
                    let a = &mut out[i];
                    a.pixels.extend(b.pixels);
                    a.bbox = [
                        a.bbox[0].min(b.bbox[0]),
                        a.bbox[1].min(b.bbox[1]),
                        a.bbox[2].max(b.bbox[2]),
                        a.bbox[3].max(b.bbox[3]),
                    ];
                    a.feather = a.feather.max(b.feather);
                    a.band = a.band.max(b.band);
                    a.set_window(w, h);
                    merged = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        if !merged {
            break;
        }
    }
    // Oben links zuerst (gleichbleibende Reihenfolge für die Fortschrittsanzeige)
    out.sort_by_key(|a| (a.bbox[1], a.bbox[0]));
    out
}

fn size_area(a: &mut Area, w: usize, h: usize) {
    let r = (a.pixels.len() as f32 / std::f32::consts::PI).sqrt();
    a.feather = (0.35 * r).clamp(1.5, 16.0);
    a.band = (0.3 * r).clamp(2.0, 10.0);
    a.set_window(w, h);
}

/// Abstand jedes Fensterpixels zur Auswahl (Chamfer 1/√2, zwei Durchläufe).
fn distance(inside: &[bool], w: usize, h: usize) -> Vec<f32> {
    let big = (w + h) as f32 * 2.0;
    let mut d: Vec<f32> = inside.iter().map(|i| if *i { 0.0 } else { big }).collect();
    let s2 = SQRT_2;
    for y in 0..h {
        for x in 0..w {
            let p = y * w + x;
            let mut v = d[p];
            if x > 0 {
                v = v.min(d[p - 1] + 1.0);
            }
            if y > 0 {
                v = v.min(d[p - w] + 1.0);
                if x > 0 {
                    v = v.min(d[p - w - 1] + s2);
                }
                if x + 1 < w {
                    v = v.min(d[p - w + 1] + s2);
                }
            }
            d[p] = v;
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let p = y * w + x;
            let mut v = d[p];
            if x + 1 < w {
                v = v.min(d[p + 1] + 1.0);
            }
            if y + 1 < h {
                v = v.min(d[p + w] + 1.0);
                if x + 1 < w {
                    v = v.min(d[p + w + 1] + s2);
                }
                if x > 0 {
                    v = v.min(d[p + w - 1] + s2);
                }
            }
            d[p] = v;
        }
    }
    d
}

/// Bessert die ausgewählten Bereiche aus (Deckkraft je Pixel, Größe wie `img`).
/// `progress(fertig, gesamt)` je Bereich.
pub fn heal(
    img: &ImageF32,
    alpha: &[f32],
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
) -> Result<Patch> {
    let (w, h) = (img.width, img.height);
    let sel: Vec<bool> = alpha.par_iter().map(|a| *a > 0.3).collect();
    if sel.len() != w * h || !sel.iter().any(|b| *b) {
        return Err(Error::Params(
            tr_s("Die Auswahl ist leer", "The selection is empty").into(),
        ));
    }
    let areas = areas(&sel, w, h);
    drop(sel);
    let windows: Vec<[usize; 4]> = areas.iter().map(|a| a.window).collect();
    let mut parts = Vec::with_capacity(areas.len());
    for (k, a) in areas.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Params(tr_s("Abgebrochen", "Canceled").into()));
        }
        progress(k, areas.len());
        if let Some(p) = heal_area(img, a, &windows) {
            parts.push(p);
        }
    }
    progress(areas.len(), areas.len());
    Ok(Patch {
        width: w,
        height: h,
        parts,
    })
}

/// Fenster eines Bereichs, aufbereitet für Suche und Angleichen
struct Local {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    /// Pixel, die ersetzt werden (Auswahl und Übergang) und ihre Deckkraft
    fill: Vec<usize>,
    cover: Vec<f32>,
    /// Pixel des Randes, an dem angeglichen wird
    rim: Vec<usize>,
    /// Logarithmische Werte des Fensters
    target: Vec<[f32; 3]>,
}

fn heal_area(img: &ImageF32, a: &Area, windows: &[[usize; 4]]) -> Option<PatchPart> {
    let [x0, y0, x1, y1] = a.window;
    let (lw, lh) = (x1 - x0, y1 - y0);
    let mut inside = vec![false; lw * lh];
    for p in &a.pixels {
        let (x, y) = (*p as usize % img.width, *p as usize / img.width);
        inside[(y - y0) * lw + (x - x0)] = true;
    }
    let dist = distance(&inside, lw, lh);
    let (fz, band) = (a.feather, a.band);
    let mut fill = Vec::new();
    let mut cover = Vec::new();
    let mut rim = Vec::new();
    for (i, d) in dist.iter().enumerate() {
        if *d <= fz {
            fill.push(i);
            cover.push(if *d <= 0.0 {
                1.0
            } else {
                1.0 - smoothstep(0.0, fz, *d)
            });
        } else if *d <= fz + band {
            rim.push(i);
        }
    }
    if rim.is_empty() || fill.is_empty() {
        return None;
    }
    let target: Vec<[f32; 3]> = (0..lw * lh)
        .map(|i| lg(img.get(x0 + i % lw, y0 + i / lw)))
        .collect();
    let loc = Local {
        x0,
        y0,
        w: lw,
        h: lh,
        fill,
        cover,
        rim,
        target,
    };
    let donor = find_donor(img, &loc, windows);
    // Spender-Werte im Fenster (ohne Spender: Mittel des Randes, also nur glätten)
    let src: Vec<[f32; 3]> = match donor {
        Some((dx, dy)) => (0..lw * lh)
            .map(|i| {
                let x = (x0 + i % lw) as isize + dx;
                let y = (y0 + i / lw) as isize + dy;
                lg(img.get(x as usize, y as usize))
            })
            .collect(),
        None => {
            let mut m = [0f32; 3];
            for p in &loc.rim {
                for k in 0..3 {
                    m[k] += loc.target[*p][k];
                }
            }
            let m = m.map(|v| v / loc.rim.len() as f32);
            vec![m; lw * lh]
        }
    };
    let membrane = membrane(&loc, &src);

    // Teil: Rechteck um die ersetzten Pixel
    let (mut bx0, mut by0, mut bx1, mut by1) = (usize::MAX, usize::MAX, 0, 0);
    for p in &loc.fill {
        let (x, y) = (p % lw, p / lw);
        bx0 = bx0.min(x);
        by0 = by0.min(y);
        bx1 = bx1.max(x + 1);
        by1 = by1.max(y + 1);
    }
    let (pw, ph) = (bx1 - bx0, by1 - by0);
    let mut rgb = vec![[0f32; 3]; pw * ph];
    let mut alpha = vec![0u8; pw * ph];
    for (n, p) in loc.fill.iter().enumerate() {
        let (x, y) = (p % lw, p / lw);
        let o = (y - by0) * pw + (x - bx0);
        let mut c = [0f32; 3];
        for k in 0..3 {
            c[k] = ((src[*p][k] + membrane[*p][k]).exp() - LOG_EPS).max(0.0);
        }
        rgb[o] = c;
        alpha[o] = (loc.cover[n] * 255.0).round() as u8;
    }
    Some(PatchPart {
        x: x0 + bx0,
        y: y0 + by0,
        w: pw,
        h: ph,
        rgb,
        alpha,
    })
}

/// Sucht einen Spender: eine Verschiebung des Fensters in die Nähe, die nicht
/// über den Bildrand und keine andere Auswahl reicht, mit ähnlicher Struktur am
/// Rand und ruhigem Inneren.
fn find_donor(img: &ImageF32, loc: &Local, windows: &[[usize; 4]]) -> Option<(isize, isize)> {
    let (w, h) = (img.width as isize, img.height as isize);
    let span = loc.w.max(loc.h) as f32;
    let valid = |dx: isize, dy: isize| -> bool {
        let x0 = loc.x0 as isize + dx;
        let y0 = loc.y0 as isize + dy;
        if x0 < 0 || y0 < 0 || x0 + loc.w as isize > w || y0 + loc.h as isize > h {
            return false;
        }
        let r = [
            x0 as usize,
            y0 as usize,
            x0 as usize + loc.w,
            y0 as usize + loc.h,
        ];
        !windows.iter().any(|o| overlaps(&r, o))
    };
    let cost = |dx: isize, dy: isize| -> f32 {
        let at = |i: usize| {
            let x = (loc.x0 + i % loc.w) as isize + dx;
            let y = (loc.y0 + i / loc.w) as isize + dy;
            lg(img.get(x as usize, y as usize))
        };
        // Rand: Unterschied nach Abzug des mittleren Unterschieds
        let n = loc.rim.len() as f32;
        let diffs: Vec<[f32; 3]> = loc
            .rim
            .iter()
            .map(|p| {
                let d = at(*p);
                std::array::from_fn(|k| loc.target[*p][k] - d[k])
            })
            .collect();
        let mu: [f32; 3] = std::array::from_fn(|k| diffs.iter().map(|d| d[k]).sum::<f32>() / n);
        let ring = diffs
            .iter()
            .map(|d| (0..3).map(|k| (d[k] - mu[k]).powi(2)).sum::<f32>())
            .sum::<f32>()
            / n;
        // Inneres: ruhig (keine Kante, kein Auge, kein weiterer Fleck)
        let vals: Vec<[f32; 3]> = loc.fill.iter().map(|p| at(*p)).collect();
        let m = vals.len() as f32;
        let mean: [f32; 3] = std::array::from_fn(|k| vals.iter().map(|v| v[k]).sum::<f32>() / m);
        let var = vals
            .iter()
            .map(|v| (0..3).map(|k| (v[k] - mean[k]).powi(2)).sum::<f32>())
            .sum::<f32>()
            / m;
        let shift = mu.iter().map(|v| v * v).sum::<f32>();
        let far = ((dx * dx + dy * dy) as f32).sqrt() / span;
        ring + 0.5 * var + 0.3 * shift + 0.002 * far
    };
    let mut best: Option<((isize, isize), f32)> = None;
    let consider = |dx: isize, dy: isize, best: &mut Option<((isize, isize), f32)>| {
        if (dx, dy) == (0, 0) || !valid(dx, dy) {
            return;
        }
        let c = cost(dx, dy);
        if best.is_none_or(|(_, b)| c < b) {
            *best = Some(((dx, dy), c));
        }
    };
    for (ring, f) in [1.05f32, 1.5, 2.1, 3.0].iter().enumerate() {
        let n = 16;
        for i in 0..n {
            let ang = (i as f32 + 0.5 * (ring % 2) as f32) / n as f32 * std::f32::consts::TAU;
            let d = span * f;
            consider(
                (d * ang.cos()).round() as isize,
                (d * ang.sin()).round() as isize,
                &mut best,
            );
        }
    }
    // Verfeinern in kleiner werdenden Schritten
    let mut step = (span / 4.0).round() as isize;
    while step >= 1 {
        let Some(((bx, by), _)) = best else {
            break;
        };
        for (sx, sy) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            consider(bx + sx * step, by + sy * step, &mut best);
        }
        step /= 2;
    }
    best.map(|(o, _)| o)
}

/// Glatte Angleichung: am Rand Ziel − Spender, dazwischen harmonisch
/// (Laplace-Gleichung; Start mit gewichtetem Mittel des Randes, dann
/// Gauß-Seidel).
fn membrane(loc: &Local, src: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let (w, h) = (loc.w, loc.h);
    let mut m = vec![[0f32; 3]; w * h];
    // 0 = außerhalb, 1 = Rand (fest), 2 = gesucht
    let mut role = vec![0u8; w * h];
    for p in &loc.rim {
        role[*p] = 1;
        m[*p] = std::array::from_fn(|k| loc.target[*p][k] - src[*p][k]);
    }
    for p in &loc.fill {
        role[*p] = 2;
    }
    // Start: Shepard-Mittel über höchstens 160 Randpunkte
    let step = loc.rim.len().div_ceil(160).max(1);
    let samples: Vec<(f32, f32, [f32; 3])> = loc
        .rim
        .iter()
        .step_by(step)
        .map(|p| ((p % w) as f32, (p / w) as f32, m[*p]))
        .collect();
    for p in &loc.fill {
        let (x, y) = ((p % w) as f32, (p / w) as f32);
        let mut acc = [0f32; 3];
        let mut ws = 0f32;
        for (sx, sy, v) in &samples {
            let d2 = (sx - x).powi(2) + (sy - y).powi(2);
            let wt = 1.0 / (d2 * d2).max(1e-3);
            for k in 0..3 {
                acc[k] += wt * v[k];
            }
            ws += wt;
        }
        m[*p] = acc.map(|v| v / ws);
    }
    // Gauß-Seidel über die gesuchten Pixel
    let iters = ((w.max(h) as f32).sqrt() * 8.0).clamp(20.0, 200.0) as usize;
    for _ in 0..iters {
        for p in &loc.fill {
            let (x, y) = (p % w, p / w);
            let mut acc = [0f32; 3];
            let mut n = 0f32;
            let mut add = |q: usize| {
                if role[q] != 0 {
                    for k in 0..3 {
                        acc[k] += m[q][k];
                    }
                    n += 1.0;
                }
            };
            if x > 0 {
                add(p - 1);
            }
            if x + 1 < w {
                add(p + 1);
            }
            if y > 0 {
                add(p - w);
            }
            if y + 1 < h {
                add(p + w);
            }
            if n > 0.0 {
                m[*p] = acc.map(|v| v / n);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Haut mit feiner Struktur (Pseudozufall), einem roten Fleck und einem
    /// dunklen Muttermal
    /// Abdunkeln des Schorfs je Kanal: rotbraun wie gemessene Pickelreste
    /// (dunkler 0,18, röter 0,028): nach Rot je Dunkel ein Muttermal, aber über
    /// `mole_red_max`
    const SCAB: [f32; 3] = [0.5, 0.72, 0.7];

    fn skin_image(w: usize, h: usize) -> ImageF32 {
        ImageF32::from_fn(w, h, |x, y| {
            let n = ((x * 7919 + y * 104_729) % 1013) as f32 / 1013.0 - 0.5;
            let base = [0.32, 0.2, 0.15].map(|v| v * (1.0 + 0.06 * n));
            let spot = |cx: f32, cy: f32, r: f32| {
                let d2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                (-d2 / (2.0 * r * r)).exp()
            };
            let p = spot(120.0, 100.0, 4.0);
            // Muttermal: scharf begrenzt (Radius 5, Rand 1 px)
            let md = ((x as f32 - 260.0).powi(2) + (y as f32 - 200.0).powi(2)).sqrt();
            let mole = 1.0 - smoothstep(4.5, 5.5, md);
            // Schorf: ebenso scharf und dunkel, aber rotbraun
            let sd = ((x as f32 - 330.0).powi(2) + (y as f32 - 90.0).powi(2)).sqrt();
            let scab = 1.0 - smoothstep(4.5, 5.5, sd);
            [
                base[0] * (1.0 - 0.05 * p) * (1.0 - 0.6 * mole) * (1.0 - SCAB[0] * scab),
                base[1] * (1.0 - 0.35 * p) * (1.0 - 0.65 * mole) * (1.0 - SCAB[1] * scab),
                base[2] * (1.0 - 0.3 * p) * (1.0 - 0.7 * mole) * (1.0 - SCAB[2] * scab),
            ]
        })
    }

    fn region(w: usize, h: usize) -> SkinRegion {
        SkinRegion {
            x: 0,
            y: 0,
            width: w,
            height: h,
            skin: vec![1.0; w * h],
            face_size: 600.0,
        }
    }

    #[test]
    fn finds_blemish_and_mole() {
        let (w, h) = (400, 320);
        let img = skin_image(w, h);
        let spots = detect(&img, &region(w, h), &Tuning::default());
        let at = |x: f32, y: f32| {
            spots
                .iter()
                .find(|s| (s.x - x).abs() < 4.0 && (s.y - y).abs() < 4.0)
        };
        let p = at(120.0, 100.0).expect("Fleck gefunden");
        assert_eq!(p.kind, SpotKind::Blemish);
        assert!(p.radius > 4.0 && p.radius < 20.0, "{p:?}");
        let m = at(260.0, 200.0).expect("Muttermal gefunden");
        assert_eq!(m.kind, SpotKind::Mole);
        // Rotbraun (abheilender Pickel) ist kein Muttermal
        let s = at(330.0, 90.0).expect("Schorf gefunden");
        assert_eq!(s.kind, SpotKind::Blemish, "{s:?}");
        assert_eq!(spots.len(), 3, "{spots:?}");
    }

    /// Haut mit einer runden Erhebung (Radius `s`), Licht von links oben:
    /// helle und dunkle Hälfte, kein Farbunterschied
    fn bump_image(w: usize, h: usize, (cx, cy): (f32, f32), s: f32, amp: f32) -> ImageF32 {
        let base = skin_image(w, h);
        let (lx, ly) = (-SQRT_2 / 2.0, -SQRT_2 / 2.0);
        ImageF32::from_fn(w, h, |x, y| {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let hgt = (-(dx * dx + dy * dy) / (2.0 * s * s)).exp();
            let f = 1.0 + amp * (dx * lx + dy * ly) / s * hgt;
            base.data[y * w + x].map(|v| v * f)
        })
    }

    #[test]
    fn finds_raised_bump_as_one_spot() {
        let (w, h) = (400, 320);
        let img = bump_image(w, h, (200.0, 240.0), 5.0, 0.35);
        let spots = detect(&img, &region(w, h), &Tuning::default());
        let b = spots
            .iter()
            .find(|s| s.kind == SpotKind::Bump)
            .expect("Unebenheit gefunden");
        // Mitte zwischen den Hälften, Kreis deckt beide ab
        assert!(
            (b.x - 200.0).abs() < 4.0 && (b.y - 240.0).abs() < 4.0,
            "{b:?}"
        );
        assert!(b.radius >= 7.0 && b.radius < 25.0, "{b:?}");
        // Nicht zusätzlich als Fleck oder Muttermal
        let near = spots
            .iter()
            .filter(|s| (s.x - 200.0).hypot(s.y - 240.0) < 12.0)
            .count();
        assert_eq!(near, 1, "{spots:?}");
        // Eine schwache Erhebung findet nur die gründliche Suche
        let faint = bump_image(w, h, (200.0, 240.0), 5.0, 0.22);
        let found = |l| {
            detect(&faint, &region(w, h), &Tuning::for_level(l))
                .iter()
                .any(|s| s.kind == SpotKind::Bump && (s.x - 200.0).hypot(s.y - 240.0) < 12.0)
        };
        assert!(found(Thoroughness::Thorough));
        assert!(!found(Thoroughness::Normal) && !found(Thoroughness::Gentle));
    }

    #[test]
    fn plain_skin_has_no_spots() {
        let (w, h) = (300, 300);
        let img = ImageF32::from_fn(w, h, |x, y| {
            let n = ((x * 7919 + y * 104_729) % 1013) as f32 / 1013.0 - 0.5;
            // sanfter Verlauf wie Licht über eine Wange
            let g = 0.8 + 0.4 * x as f32 / w as f32;
            [0.32, 0.2, 0.15].map(|v| v * g * (1.0 + 0.06 * n))
        });
        assert!(detect(&img, &region(w, h), &Tuning::default()).is_empty());
    }

    #[test]
    fn outside_the_skin_nothing_is_found() {
        let (w, h) = (400, 320);
        let img = skin_image(w, h);
        let mut r = region(w, h);
        // Linke Hälfte ist keine Haut: der Fleck bei x = 120 liegt dort
        for y in 0..h {
            for x in 0..200 {
                r.skin[y * w + x] = 0.0;
            }
        }
        let spots = detect(&img, &r, &Tuning::default());
        assert!(spots.iter().all(|s| s.x > 200.0), "{spots:?}");
    }

    #[test]
    fn heal_removes_spot_and_keeps_texture() {
        let (w, h) = (400, 320);
        let img = skin_image(w, h);
        let mut alpha = vec![0f32; w * h];
        for y in 90..111 {
            for x in 110..131 {
                if (x as f32 - 120.0).powi(2) + (y as f32 - 100.0).powi(2) <= 100.0 {
                    alpha[y * w + x] = 1.0;
                }
            }
        }
        let patch = heal(&img, &alpha, &|_, _| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(patch.parts.len(), 1);
        let mut out = img.clone();
        patch.apply(&mut out);
        // Mitte des Flecks: wieder wie die Haut ringsum (Grün war um 35 % gesenkt)
        let c = out.get(120, 100);
        assert!((c[1] / 0.2 - 1.0).abs() < 0.08, "{c:?}");
        // Struktur bleibt: die Werte im Fleck sind nicht alle gleich
        let vals: Vec<f32> = (95..106).map(|x| out.get(x, 100)[1]).collect();
        let spread = vals.iter().cloned().fold(f32::MIN, f32::max)
            - vals.iter().cloned().fold(f32::MAX, f32::min);
        assert!(spread > 0.002, "{vals:?}");
        // Außerhalb unverändert
        assert_eq!(out.get(20, 20), img.get(20, 20));
    }

    #[test]
    fn blur_keeps_mean_and_separates_small_sigmas() {
        let (w, h) = (64, 64);
        let mut v = vec![0f32; w * h];
        v[32 * w + 32] = 1.0;
        let a = gauss(&v, w, h, 1.0);
        let b = gauss(&v, w, h, 1.0 * SQRT_2);
        assert!((a.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        assert!(a[32 * w + 32] > b[32 * w + 32] * 1.3);
    }

    #[test]
    fn empty_selection_is_an_error() {
        let img = ImageF32::from_fn(10, 10, |_, _| [0.5; 3]);
        assert!(heal(&img, &[0.0; 100], &|_, _| {}, &AtomicBool::new(false)).is_err());
    }
}
