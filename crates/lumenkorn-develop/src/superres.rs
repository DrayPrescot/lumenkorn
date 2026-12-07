//! Super-Auflösung: ein Foto mit einem KI-Modell auf doppelte Kantenlänge
//! vergrößern, wie „Verbessern → Super-Auflösung“ in Lightroom. Das Ergebnis
//! ist eine neue, verlustfreie DNG-Datei (16-Bit-Gleitkomma, siehe
//! [`crate::dng::FloatTileWriter`]), die Lumenkorn wie das Original entwickelt.
//!
//! - **Eingabe** ist die vorbereitete lineare Quelle: Rauschreduzierung,
//!   Reparaturen und Objektivkorrektur eingerechnet ([`SrInput::prepare`]),
//!   alles danach – Weißabgleich, Belichtung, Masken … – bleibt einstellbar.
//!   Kamera-Weißabgleich und Lichterschutz stehen in den Angaben der Datei.
//! - **Kodierung:** Das Modell kennt fertige sRGB-Fotos. Die linearen Werte
//!   werden um zwei Blenden abgedunkelt, über eine weiche Schulter auf 0…1
//!   gebracht und sRGB-kodiert (gemessen an sieben Kameras: so nah am Ergebnis
//!   auf dem entwickelten Bild wie möglich), danach exakt zurückgerechnet.
//! - **Kacheln:** 256 px Eingabe mit 24 px gespiegeltem Rand – mehr als der
//!   Wirkradius des Netzes (18 Faltungen 3×3) –, der Kern ist also genau das,
//!   was das Netz am Stück liefern würde: keine Nähte. Eine Kachel ergibt genau
//!   eine DNG-Kachel (512 px); im Speicher liegt nie das ganze Ergebnis.
//! - **Rückprojektion:** Das Modell verschiebt Farbe und Helligkeit leicht.
//!   Verkleinert muss das Ergebnis wieder das Original ergeben; die Abweichung
//!   wird (weich vergrößert) abgezogen. Feine Details bleiben, Farbe und
//!   Helligkeit stammen exakt vom Original.
//! - **Zuschnitt:** Ist das Foto zugeschnitten, wird nur der Zuschnitt (mit
//!   etwas Umgebung) vergrößert ([`plan`]); Zuschnitt und Masken der neuen
//!   Fassung werden auf diesen Ausschnitt umgerechnet. Geraderichten bleibt
//!   einstellbar (eine Drehung um die Bildmitte lässt sich exakt umrechnen);
//!   bei korrigierter Perspektive hängt die Abbildung von der Bildgröße ab,
//!   dann wird weiter das ganze Foto vergrößert. Lichter/Tiefen, Klarheit und
//!   Dunst rechnen mit Karten relativ zur Bildgröße und wirken auf dem
//!   Ausschnitt etwas örtlicher.

use crate::archive::{ArchiveInfo, Encoding};
use crate::color::{linear_to_srgb, srgb_to_linear};
use crate::dng::{FLOAT_TILE, FloatParts, FloatTileWriter, encode_float_tile};
use crate::error::{Error, Result};
use crate::geometry::{Warp, crop_rect, inv3};
use crate::i18n::tr_s;
use crate::image_f32::ImageF32;
use crate::masks::GrayMask;
use crate::output::ExportMeta;
use crate::params::{Crop, DevelopParams, MaskShape};
use rayon::prelude::*;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Vergrößerung je Kante
pub const SCALE: usize = 2;
/// Eingabe je Kachel ohne Rand (ergibt eine DNG-Kachel)
const CORE: usize = FLOAT_TILE / SCALE;
/// Gespiegelter Rand je Seite: mehr als der Wirkradius des Netzes
pub const MARGIN: usize = 24;
/// Abdunklung vor der Kodierung (zwei Blenden)
const GAIN: f32 = 0.25;
/// Größte Eingabe: Das Ergebnis hat viermal so viele Pixel, und beim Öffnen
/// liegt es einmal in Gleitkomma im Speicher (bei 50 MP rund 2,4 GB)
pub const MAX_INPUT_PIXELS: usize = 50_000_000;
/// Größte Quelle: Auch für einen Zuschnitt wird das ganze Foto geladen und
/// vorbereitet (bei 120 MP rund 1,4 GB in Gleitkomma)
pub const MAX_SOURCE_PIXELS: usize = 120_000_000;
/// Kantenlänge der eingebetteten Vorschau
const PREVIEW: usize = 2560;

/// Was vergrößert wird: die vorbereitete lineare Quelle, aufrecht
pub struct SrInput {
    pub image: ImageF32,
    /// Szenenbezogen (RAW, lineares EXR) oder für die Anzeige gerendert
    pub scene: bool,
    pub kelvin: Option<f32>,
    pub highlight_ev: f32,
}

impl SrInput {
    /// Bereitet die Quelle vor wie die Pipeline: Rauschreduzierung,
    /// Reparaturen und Objektivkorrektur der Bearbeitung `params`.
    pub fn prepare(
        src: crate::Source,
        params: &crate::DevelopParams,
        opts: &crate::RenderOptions,
    ) -> Self {
        let crate::Source {
            kind,
            mut image,
            lens,
            as_shot_kelvin,
            highlight_ev,
            ..
        } = src;
        crate::pipeline::prepare_in_place(&mut image, lens.as_deref(), params, opts);
        Self {
            image,
            scene: kind == crate::SourceKind::Raw,
            kelvin: as_shot_kelvin,
            highlight_ev,
        }
    }

    /// Nur den Ausschnitt `w` behalten (siehe [`plan`])
    pub fn crop_to(&mut self, w: Window) {
        let img = &self.image;
        let (x0, y0) = (w.x.min(img.width), w.y.min(img.height));
        let (cw, ch) = (w.width.min(img.width - x0), w.height.min(img.height - y0));
        self.image = ImageF32::from_fn(cw, ch, |x, y| img.get(x0 + x, y0 + y));
    }
}

/// Bearbeitung für die vergrößerte Fassung: Rauschreduzierung, Reparaturen
/// und Objektivkorrektur stecken schon darin, alles andere gilt weiter
/// (Masken und Zuschnitt sind normiert und passen auf jede Größe).
pub fn params_for_result(params: &DevelopParams) -> DevelopParams {
    let mut p = params.clone();
    p.denoise = None;
    p.repairs.clear();
    p.lens_correction = false;
    // Die Oberflächenkarte gehört zum Original; Licht im Ergebnis neu setzen
    p.relight = Default::default();
    p
}

/// Ausschnitt der Quelle in Pixeln (Originalausrichtung wie
/// [`SrInput::prepare`])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// Was von einem Foto vergrößert wird
#[derive(Debug, Clone)]
pub struct Plan {
    /// Ausschnitt der Quelle; `None`: das ganze Foto
    pub window: Option<Window>,
    /// Pixel, die das Modell rechnet (Ausschnitt bzw. ganzes Foto)
    pub input_pixels: usize,
    /// Größe nach Drehen und Zuschnitt vorher und im Ergebnis – so groß wird
    /// ein Export
    pub before: (usize, usize),
    pub after: (usize, usize),
    /// Zugeschnitten, aber die Perspektive ist korrigiert: ganzes Foto
    pub perspective: bool,
    /// Bearbeitung der neuen Fassung: ohne Eingerechnetes
    /// ([`params_for_result`]), Zuschnitt und Masken auf den Ausschnitt
    /// umgerechnet. KI-Masken (Dateien) passt [`window_mask`] an.
    pub params: DevelopParams,
}

/// Rand um den Zuschnitt (Pixel der Quelle): Bis dorthin sieht das Netz echte
/// Umgebung statt Spiegelung, das Ergebnis im Zuschnitt ist also dasselbe wie
/// beim ganzen Foto; Geraderichten tastet etwas darüber hinaus ab.
const CONTEXT: f64 = MARGIN as f64;
/// Deckt der Ausschnitt fast das ganze Foto ab, wird das ganze vergrößert
/// (der Zuschnitt bleibt dann änderbar)
const MAX_WINDOW_SHARE: f64 = 0.9;

/// Plant die Vergrößerung eines Fotos der Größe `width`×`height`
/// (Originalausrichtung) mit der Bearbeitung `params`.
pub fn plan(width: usize, height: usize, params: &DevelopParams) -> Plan {
    let p = params.sanitized();
    let (fw, fh) = if p.rotate % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    };
    let cropped = |w: usize, h: usize, c: Option<Crop>| match c {
        Some(c) if w > 0 && h > 0 => {
            let (_, _, cw, ch) = crop_rect(w, h, c);
            (cw, ch)
        }
        _ => (w, h),
    };
    let before = cropped(fw, fh, p.crop);
    let whole = |perspective| Plan {
        window: None,
        input_pixels: width * height,
        before,
        after: cropped(fw * SCALE, fh * SCALE, p.crop),
        perspective,
        params: params_for_result(params),
    };
    let Some(crop) = p.crop.filter(|_| fw > 0 && fh > 0) else {
        return whole(false);
    };
    if p.perspective_vertical != 0.0 || p.perspective_horizontal != 0.0 {
        return whole(true);
    }
    let Some((r, crop2)) = frame_window(fw, fh, &p, crop) else {
        return whole(false);
    };
    let (ww, wh) = (r[2] - r[0], r[3] - r[1]);
    if (ww * wh) as f64 > MAX_WINDOW_SHARE * (fw * fh) as f64 {
        return whole(false);
    }
    let win = frame_to_source(r, p.rotate, p.flip_horizontal, width, height);
    let mut result = params_for_result(params);
    result.crop = crop2;
    shift_masks(&mut result, width, height, win);
    Plan {
        window: Some(win),
        input_pixels: ww * wh,
        before,
        after: cropped(ww * SCALE, wh * SCALE, crop2),
        perspective: false,
        params: result,
    }
}

/// Projektive Abbildung (zeilenweise 3×3) auf einen Punkt anwenden
fn map(m: &[f64; 9], x: f64, y: f64) -> Option<(f64, f64)> {
    let z = m[6] * x + m[7] * y + m[8];
    (z.abs() > 1e-12).then(|| {
        (
            (m[0] * x + m[1] * y + m[2]) / z,
            (m[3] * x + m[4] * y + m[5]) / z,
        )
    })
}

fn warp_matrix(w: &Warp) -> [f64; 9] {
    w.m.map(f64::from)
}

fn inverse(m: &[f64; 9]) -> Option<[f64; 9]> {
    let a = inv3(&[[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]])?;
    Some(std::array::from_fn(|i| a[i / 3][i % 3]))
}

/// Ausschnitt im gedrehten Rahmen (`fw`×`fh`, Pixel: x0, y0, x1, y1), der den
/// Zuschnitt samt Rand enthält, und der Zuschnitt darin. Mit Geraderichten
/// wird der Ausschnitt so weit vergrößert, bis der Zuschnitt nach dem (dort
/// eigenen) Vergrößern gegen leere Ecken noch ganz hineinpasst – im
/// äußersten Fall ist es das ganze Foto.
fn frame_window(
    fw: usize,
    fh: usize,
    p: &DevelopParams,
    crop: Crop,
) -> Option<([usize; 4], Option<Crop>)> {
    let (fwf, fhf) = (fw as f64, fh as f64);
    let warp = Warp::new(fw, fh, p).map(|w| warp_matrix(&w));
    let (x0, y0) = (crop.x as f64 * fwf, crop.y as f64 * fhf);
    let (x1, y1) = (x0 + crop.w as f64 * fwf, y0 + crop.h as f64 * fhf);
    // Ecken des Zuschnitts im Rahmen vor dem Geraderichten
    let pts: Vec<(f64, f64)> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .iter()
        .map(|&(x, y)| match &warp {
            Some(m) => map(m, x, y),
            None => Some((x, y)),
        })
        .collect::<Option<_>>()?;
    let bounds = |pts: &[(f64, f64)]| {
        pts.iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, &(x, y)| {
                [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
            })
    };
    let b = bounds(&pts);
    // Mit Geraderichten bekommt der Ausschnitt das Seitenverhältnis des Fotos:
    // Die Vergrößerung gegen leere Ecken hängt nur davon ab, der Ausschnitt
    // wird also genauso vergrößert wie das ganze Foto, und der Zuschnitt
    // behält seine Größe in Pixeln (die Umrechnung ist eine Verschiebung).
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let framed = |ww: f64| -> [usize; 4] {
        let ww = ww.min(fwf);
        let wh = (ww * fhf / fwf).min(fhf);
        let x0 = (cx - ww / 2.0).clamp(0.0, fwf - ww).round();
        let y0 = (cy - wh / 2.0).clamp(0.0, fhf - wh).round();
        [
            x0 as usize,
            y0 as usize,
            ((x0 + ww).round() as usize).min(fw),
            ((y0 + wh).round() as usize).min(fh),
        ]
    };
    let mut ww = (b[2] - b[0] + 2.0 * CONTEXT).max((b[3] - b[1] + 2.0 * CONTEXT) * fwf / fhf);
    let mut r = if warp.is_some() {
        framed(ww)
    } else {
        // Auf ganze Pixel nach außen (Rundungsrauschen der normierten Werte nicht)
        let (lo, hi) = (|v: f64| (v + 1e-3).floor(), |v: f64| (v - 1e-3).ceil());
        [
            lo(b[0] - CONTEXT).clamp(0.0, fwf) as usize,
            lo(b[1] - CONTEXT).clamp(0.0, fhf) as usize,
            hi(b[2] + CONTEXT).clamp(0.0, fwf) as usize,
            hi(b[3] + CONTEXT).clamp(0.0, fhf) as usize,
        ]
    };
    for _ in 0..64 {
        let (rw, rh) = (r[2].saturating_sub(r[0]), r[3].saturating_sub(r[1]));
        if rw == 0 || rh == 0 {
            return None;
        }
        // Zuschnitt im Ausschnitt nach dessen Geraderichten
        let inv = match Warp::new(rw, rh, p) {
            Some(w) => Some(inverse(&warp_matrix(&w))?),
            None => None,
        };
        let q: Vec<(f64, f64)> = pts
            .iter()
            .map(|&(x, y)| {
                let (sx, sy) = (x - r[0] as f64, y - r[1] as f64);
                match &inv {
                    Some(m) => map(m, sx, sy),
                    None => Some((sx, sy)),
                }
            })
            .collect::<Option<_>>()?;
        let c = bounds(&q);
        let n = [
            c[0] / rw as f64,
            c[1] / rh as f64,
            c[2] / rw as f64,
            c[3] / rh as f64,
        ];
        const EPS: f64 = 1e-4;
        if n[0] >= -EPS && n[1] >= -EPS && n[2] <= 1.0 + EPS && n[3] <= 1.0 + EPS {
            let (nx, ny) = (n[0].clamp(0.0, 1.0), n[1].clamp(0.0, 1.0));
            let c = Crop {
                x: nx as f32,
                y: ny as f32,
                w: (n[2].clamp(0.0, 1.0) - nx) as f32,
                h: (n[3].clamp(0.0, 1.0) - ny) as f32,
            };
            // Wie beim Speichern: ein (fast) voller Zuschnitt ist keiner
            let crop2 = DevelopParams {
                crop: Some(c),
                ..Default::default()
            }
            .sanitized()
            .crop;
            return Some((r, crop2));
        }
        if r == [0, 0, fw, fh] {
            return None;
        }
        // Passt der Zuschnitt nach dem Geraderichten nicht ganz hinein: größer
        ww = (ww * 1.125).max(ww + 16.0);
        r = framed(ww);
    }
    None
}

/// Rechteck im gedrehten (und gespiegelten) Rahmen → Quelle in
/// Originalausrichtung (`width`×`height`). Umkehrung von
/// `geometry::rotate_quarters` und `flip_h`.
fn frame_to_source(r: [usize; 4], rotate: u8, flip: bool, width: usize, height: usize) -> Window {
    let fw = if rotate % 2 == 1 { height } else { width };
    let (w, h) = (width as i64, height as i64);
    let back = |tx: usize, ty: usize| -> (i64, i64) {
        let tx = if flip { fw - tx } else { tx } as i64;
        let ty = ty as i64;
        match rotate % 4 {
            1 => (ty, h - tx),
            2 => (w - tx, h - ty),
            3 => (w - ty, tx),
            _ => (tx, ty),
        }
    };
    let (a, b) = (back(r[0], r[1]), back(r[2], r[3]));
    let (x0, x1) = (a.0.min(b.0).clamp(0, w), a.0.max(b.0).clamp(0, w));
    let (y0, y1) = (a.1.min(b.1).clamp(0, h), a.1.max(b.1).clamp(0, h));
    Window {
        x: x0 as usize,
        y: y0 as usize,
        width: (x1 - x0) as usize,
        height: (y1 - y0) as usize,
    }
}

/// Masken (normiert auf die ganze Quelle) auf den Ausschnitt umrechnen.
/// Radien gelten relativ zur langen Kante.
fn shift_masks(p: &mut DevelopParams, width: usize, height: usize, win: Window) {
    let (w, h) = (width as f32, height as f32);
    let (wx, wy) = (win.x as f32, win.y as f32);
    let (ww, wh) = (win.width.max(1) as f32, win.height.max(1) as f32);
    let pt = |x: f32, y: f32| ((x * w - wx) / ww, (y * h - wy) / wh);
    let radius = w.max(h) / ww.max(wh);
    for layer in &mut p.masks {
        for shape in &mut layer.shapes {
            match shape {
                MaskShape::Linear { x0, y0, x1, y1, .. } => {
                    (*x0, *y0) = pt(*x0, *y0);
                    (*x1, *y1) = pt(*x1, *y1);
                }
                MaskShape::Radial { cx, cy, rx, ry, .. } => {
                    (*cx, *cy) = pt(*cx, *cy);
                    *rx *= radius;
                    *ry *= radius;
                }
                MaskShape::Brush { strokes, .. } => {
                    for s in strokes {
                        for q in &mut s.points {
                            let (x, y) = pt(q[0], q[1]);
                            *q = [x, y];
                        }
                        s.radius *= radius;
                    }
                }
                MaskShape::Color { samples, .. } => {
                    for s in samples {
                        (s.x, s.y) = pt(s.x, s.y);
                    }
                }
                MaskShape::Raster { prompt, .. } => {
                    // Klickpunkte außerhalb des Ausschnitts gehören nicht mehr dazu
                    for q in prompt.iter_mut() {
                        (q.x, q.y) = pt(q.x, q.y);
                    }
                    prompt.retain(|q| (0.0..=1.0).contains(&q.x) && (0.0..=1.0).contains(&q.y));
                }
            }
        }
    }
}

/// KI-Maske (normiert auf die ganze Quelle `width`×`height`) für den
/// Ausschnitt `win` neu abtasten, in ihrer bisherigen Auflösung
pub fn window_mask(mask: &GrayMask, width: usize, height: usize, win: Window) -> image::GrayImage {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let nw = ((mask.width as f32 * win.width as f32 / w).round() as u32).max(1);
    let nh = ((mask.height as f32 * win.height as f32 / h).round() as u32).max(1);
    image::GrayImage::from_fn(nw, nh, |x, y| {
        let u = (win.x as f32 + (x as f32 + 0.5) / nw as f32 * win.width as f32) / w;
        let v = (win.y as f32 + (y as f32 + 0.5) / nh as f32 * win.height as f32) / h;
        image::Luma([(mask.sample(u, v) * 255.0).round().clamp(0.0, 255.0) as u8])
    })
}

/// Kodierung für das Modell: abdunkeln, weiche Schulter bis zur Spitze, sRGB
#[derive(Debug, Clone, Copy)]
struct Enc {
    peak: f32,
    b: f32,
}

impl Enc {
    fn new(peak: f32) -> Self {
        let scaled = peak.max(1e-3) * GAIN;
        Self {
            peak,
            b: if scaled > 1.0 {
                (scaled - 1.0) / scaled
            } else {
                0.0
            },
        }
    }

    fn enc(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, self.peak) * GAIN;
        linear_to_srgb((x / (1.0 + self.b * x)).min(1.0))
    }

    fn dec(&self, c: f32) -> f32 {
        let v = srgb_to_linear(c.clamp(0.0, 1.0));
        (v / (1.0 - self.b * v).max(1e-6) / GAIN).min(self.peak)
    }
}

/// Höchster Wert, über dem höchstens 0,01 % der Pixel liegen
fn peak_of(img: &ImageF32) -> f32 {
    // Grob genug für eine Spitze: 1/16 Blende von 2⁻⁴ bis 2⁴
    const BINS: usize = 8 * 16;
    let hist = img
        .data
        .par_chunks(4096)
        .fold(
            || [0u64; BINS + 1],
            |mut h, c| {
                for p in c {
                    let m = p[0].max(p[1]).max(p[2]);
                    if m.is_finite() && m > 1.0 / 16.0 {
                        h[(((m.log2() + 4.0) * 16.0) as usize).min(BINS)] += 1;
                    }
                }
                h
            },
        )
        .reduce(
            || [0u64; BINS + 1],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                a
            },
        );
    let allowed = img.data.len() as u64 / 10_000;
    let mut above = 0;
    for b in (0..=BINS).rev() {
        above += hist[b];
        if above > allowed {
            return (((b + 1) as f32) / 16.0 - 4.0).exp2().clamp(1.0, 16.0);
        }
    }
    1.0
}

/// Gespiegelter Index (… 2 1 0 | 0 1 2 … n-1 | n-1 n-2 …)
fn reflect(i: isize, n: usize) -> usize {
    let n = n as isize;
    let mut i = i;
    if i < 0 {
        i = -i - 1;
    }
    if i >= n {
        i = 2 * n - i - 1;
    }
    i.clamp(0, n - 1) as usize
}

/// Gewichte der kubischen Interpolation (Catmull-Rom) für die Anteile 0,25 und
/// 0,75 – beim Vergrößern um 2 liegen die neuen Pixel genau dort
fn cubic(t: f32) -> [f32; 4] {
    let a = -0.5;
    let w = |x: f32| {
        let x = x.abs();
        if x < 1.0 {
            (a + 2.0) * x * x * x - (a + 3.0) * x * x + 1.0
        } else if x < 2.0 {
            a * x * x * x - 5.0 * a * x * x + 8.0 * a * x - 4.0 * a
        } else {
            0.0
        }
    };
    [w(1.0 + t), w(t), w(1.0 - t), w(2.0 - t)]
}

/// Ein Kanalbild (`w`×`h`) kubisch auf doppelte Größe
fn up2(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let (k0, k1) = (cubic(0.75), cubic(0.25));
    // Ausgabepixel 2i liegt bei i − 0,25, 2i+1 bei i + 0,25
    let taps = |o: usize, n: usize| -> ([usize; 4], [f32; 4]) {
        let i = (o / 2) as isize;
        let (base, k) = if o.is_multiple_of(2) {
            (i - 2, k0)
        } else {
            (i - 1, k1)
        };
        (
            std::array::from_fn(|j| (base + j as isize).clamp(0, n as isize - 1) as usize),
            k,
        )
    };
    let (w2, h2) = (w * SCALE, h * SCALE);
    let mut rows = vec![0f32; w2 * h];
    for y in 0..h {
        for x in 0..w2 {
            let (ix, kx) = taps(x, w);
            rows[y * w2 + x] = (0..4).map(|j| src[y * w + ix[j]] * kx[j]).sum();
        }
    }
    let mut out = vec![0f32; w2 * h2];
    for y in 0..h2 {
        let (iy, ky) = taps(y, h);
        for x in 0..w2 {
            out[y * w2 + x] = (0..4).map(|j| rows[iy[j] * w2 + x] * ky[j]).sum();
        }
    }
    out
}

/// Eine Kachel nach dem Modell: dekodieren, rückprojizieren, Kern ausschneiden
/// und auf eine volle DNG-Kachel auffüllen. `lr`: lineare Eingabe mit Rand
/// (`iw`×`ih`, kanalweise), `sr`: Modellausgabe (doppelte Größe, kanalweise).
#[allow(clippy::too_many_arguments)]
fn finish_tile(
    lr: &[f32],
    sr: &[f32],
    iw: usize,
    ih: usize,
    (left, top): (usize, usize),
    (cw, ch): (usize, usize),
    enc: Enc,
) -> Vec<[f32; 3]> {
    let (w2, h2) = (iw * SCALE, ih * SCALE);
    let (n, n2) = (iw * ih, w2 * h2);
    let mut out = vec![[0f32; 3]; FLOAT_TILE * FLOAT_TILE];
    for c in 0..3 {
        let lin: Vec<f32> = sr[c * n2..(c + 1) * n2]
            .iter()
            .map(|v| enc.dec(*v))
            .collect();
        // Abweichung des verkleinerten Ergebnisses vom Original
        let mut res = vec![0f32; n];
        for y in 0..ih {
            for x in 0..iw {
                let (sx, sy) = (x * 2, y * 2);
                let mean = (lin[sy * w2 + sx]
                    + lin[sy * w2 + sx + 1]
                    + lin[(sy + 1) * w2 + sx]
                    + lin[(sy + 1) * w2 + sx + 1])
                    * 0.25;
                // Ungekappt: Glanzlichter über der Spitze der Kodierung kommen so zurück
                res[y * iw + x] = lr[c * n + y * iw + x].max(0.0) - mean;
            }
        }
        let up = up2(&res, iw, ih);
        for y in 0..FLOAT_TILE {
            let sy = (top * SCALE + y.min(ch * SCALE - 1)).min(h2 - 1);
            for x in 0..FLOAT_TILE {
                let sx = (left * SCALE + x.min(cw * SCALE - 1)).min(w2 - 1);
                let i = sy * w2 + sx;
                out[y * FLOAT_TILE + x][c] = (lin[i] + up[i]).max(0.0);
            }
        }
    }
    out
}

/// Vergrößert `input` und schreibt das Ergebnis als Float-DNG nach `path`
/// (direkt; der Aufrufer schreibt in eine Zwischendatei und benennt um).
/// `model(kanalweise Eingabe 3×h×w in 0…1, w, h)` liefert 3×2h×2w.
/// Fortschritt als (fertige Kacheln, alle Kacheln).
pub fn write(
    path: &Path,
    input: &SrInput,
    meta: Option<&ExportMeta>,
    model: &mut dyn FnMut(Vec<f32>, usize, usize) -> Result<Vec<f32>>,
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
) -> Result<()> {
    let img = &input.image;
    let (w, h) = (img.width, img.height);
    if w == 0 || h == 0 {
        return Err(Error::Params("leeres Bild".into()));
    }
    if w * h > MAX_INPUT_PIXELS {
        return Err(Error::Params(crate::tr!(
            "Das Foto hat {} MP; vergrößert werden höchstens {} MP.",
            "The photo has {} MP; at most {} MP can be enlarged.",
            w * h / 1_000_000,
            MAX_INPUT_PIXELS / 1_000_000
        )));
    }
    let enc = Enc::new(peak_of(img));
    let info = ArchiveInfo {
        version: 1,
        encoding: Encoding::Float16,
        scene: input.scene,
        width: w * SCALE,
        height: h * SCALE,
        peak: 1.0,
        orientation: 1,
        kelvin: input.kelvin,
        highlight_ev: input.highlight_ev,
        lens: None,
    };
    let mut private = crate::archive::PRIVATE_TAG.to_vec();
    private.extend(serde_json::to_vec(&info).map_err(|e| Error::Params(e.to_string()))?);
    let preview = render_preview(input);
    let mut writer = FloatTileWriter::create(
        path,
        FloatParts {
            width: w * SCALE,
            height: h * SCALE,
            preview: &preview,
            developed: !input.scene,
            private,
            meta,
        },
    )?;
    let (tx, ty) = (w.div_ceil(CORE), h.div_ceil(CORE));
    let total = tx * ty;
    progress(0, total);
    for row in 0..ty {
        // Erst das Modell für die ganze Kachelzeile (nacheinander, es rechnet
        // selbst parallel bzw. auf der GPU), dann Nacharbeit und Kompression
        // parallel, geschrieben wird der Reihe nach
        let mut raw = Vec::with_capacity(tx);
        for col in 0..tx {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Params(tr_s("Abgebrochen", "Canceled").into()));
            }
            let (x0, y0) = (col * CORE, row * CORE);
            let (cw, ch) = (CORE.min(w - x0), CORE.min(h - y0));
            let (iw, ih) = (cw + 2 * MARGIN, ch + 2 * MARGIN);
            let n = iw * ih;
            let mut lr = vec![0f32; 3 * n];
            for y in 0..ih {
                let sy = reflect(y0 as isize + y as isize - MARGIN as isize, h);
                for x in 0..iw {
                    let sx = reflect(x0 as isize + x as isize - MARGIN as isize, w);
                    let p = img.data[sy * w + sx];
                    for c in 0..3 {
                        lr[c * n + y * iw + x] = p[c];
                    }
                }
            }
            let encoded: Vec<f32> = lr.iter().map(|v| enc.enc(*v)).collect();
            let sr = model(encoded, iw, ih)?;
            if sr.len() != 3 * n * SCALE * SCALE {
                return Err(Error::Params("Modellausgabe hat die falsche Größe".into()));
            }
            raw.push((lr, sr, iw, ih, cw, ch));
            progress(row * tx + col + 1, total);
        }
        let tiles: Vec<Vec<u8>> = raw
            .into_par_iter()
            .map(|(lr, sr, iw, ih, cw, ch)| {
                encode_float_tile(&finish_tile(
                    &lr,
                    &sr,
                    iw,
                    ih,
                    (MARGIN, MARGIN),
                    (cw, ch),
                    enc,
                ))
            })
            .collect::<Result<_>>()?;
        for t in &tiles {
            writer.write_tile(t)?;
        }
    }
    writer.finish()
}

/// Vorschau mit Standardeinstellungen (sieht aus wie das vergrößerte Bild)
fn render_preview(input: &SrInput) -> image::RgbImage {
    let small = input.image.downscale_to(PREVIEW);
    let src = crate::Source {
        kind: if input.scene {
            crate::SourceKind::Raw
        } else {
            crate::SourceKind::Raster
        },
        full_width: small.width,
        full_height: small.height,
        image: small,
        lens: None,
        as_shot_kelvin: input.kelvin,
        highlight_ev: input.highlight_ev,
    };
    crate::output::to_rgb8(&crate::render(&src, &crate::DevelopParams::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nächster Nachbar als „Modell“: Damit muss die Rückprojektion jedes
    /// Ergebnis wieder exakt aufs Original zurückführen
    fn nearest(input: Vec<f32>, w: usize, h: usize) -> Result<Vec<f32>> {
        let (w2, h2) = (w * 2, h * 2);
        let mut out = vec![0f32; 3 * w2 * h2];
        for c in 0..3 {
            for y in 0..h2 {
                for x in 0..w2 {
                    out[c * w2 * h2 + y * w2 + x] = input[c * w * h + (y / 2) * w + x / 2];
                }
            }
        }
        Ok(out)
    }

    fn scene(w: usize, h: usize) -> ImageF32 {
        ImageF32::from_fn(w, h, |x, y| {
            let t = x as f32 / w as f32;
            [
                0.02 + 2.5 * t * t,
                0.3 + 0.2 * ((y as f32) * 0.37).sin(),
                0.1 + 0.05 * ((x + y) % 7) as f32,
            ]
        })
    }

    #[test]
    fn encoding_round_trips() {
        for peak in [1.0, 3.0, 4.0, 9.0, 16.0] {
            let e = Enc::new(peak);
            for x in [0.0, 0.001, 0.02, 0.18, 0.9, 1.0, 2.5, peak] {
                let x = x.min(peak);
                assert!(
                    (e.dec(e.enc(x)) - x).abs() <= 1e-3 * x.max(0.01),
                    "{peak} {x}"
                );
            }
            assert!(e.enc(peak) <= 1.0);
        }
    }

    #[test]
    fn cubic_upsampling_keeps_constants_and_ramps() {
        let src = vec![0.7f32; 6 * 5];
        assert!(up2(&src, 6, 5).iter().all(|v| (v - 0.7).abs() < 1e-6));
        // Rampe: innen exakt (kubisch reproduziert Geraden)
        let ramp: Vec<f32> = (0..5).flat_map(|_| (0..8).map(|x| x as f32)).collect();
        let up = up2(&ramp, 8, 5);
        for x in 4..12 {
            assert!(
                (up[3 * 16 + x] - (x as f32 / 2.0 - 0.25)).abs() < 1e-5,
                "{x}"
            );
        }
    }

    /// Ganzer Weg mit „Modell“ nächster Nachbar: Das DNG hat doppelte Maße,
    /// Lumenkorn lädt es wie das Original (Art, Weißabgleich), und verkleinert
    /// ergibt es das Original (Rückprojektion) – auch über Kachelgrenzen
    #[test]
    fn writes_a_dng_that_shrinks_back_to_the_original() {
        let dir = tempfile::tempdir().unwrap();
        for scene_kind in [true, false] {
            let (w, h) = (600, 300); // mehrere Kacheln, angeschnittene am Rand
            let mut image = scene(w, h);
            if !scene_kind {
                for p in &mut image.data {
                    *p = p.map(|v| v.min(1.0));
                }
            }
            let input = SrInput {
                image,
                scene: scene_kind,
                kelvin: scene_kind.then_some(5200.0),
                highlight_ev: if scene_kind { 0.5 } else { 0.0 },
            };
            let path = dir.path().join(format!("sr-{scene_kind}.tmp"));
            let calls = std::cell::Cell::new(0);
            let mut model = |i: Vec<f32>, w: usize, h: usize| {
                calls.set(calls.get() + 1);
                nearest(i, w, h)
            };
            write(
                &path,
                &input,
                None,
                &mut model,
                &|_, _| {},
                &AtomicBool::new(false),
            )
            .unwrap();
            assert_eq!(
                calls.get(),
                600usize.div_ceil(CORE) * 300usize.div_ceil(CORE)
            );
            let back = crate::Source::load(&path, true, None, None).unwrap();
            assert_eq!((back.image.width, back.image.height), (w * 2, h * 2));
            assert_eq!(back.kind == crate::SourceKind::Raw, scene_kind);
            assert_eq!(back.as_shot_kelvin, input.kelvin);
            assert_eq!(back.highlight_ev, input.highlight_ev);
            assert!(back.lens.is_none());
            // 2×2-Mittel des Ergebnisses = Original (bis auf 16-Bit-Gleitkomma)
            let mut worst = 0f32;
            for y in 0..h {
                for x in 0..w {
                    let o = input.image.get(x, y);
                    for (c, oc) in o.iter().enumerate() {
                        let m = (back.image.get(2 * x, 2 * y)[c]
                            + back.image.get(2 * x + 1, 2 * y)[c]
                            + back.image.get(2 * x, 2 * y + 1)[c]
                            + back.image.get(2 * x + 1, 2 * y + 1)[c])
                            / 4.0;
                        worst = worst.max((m - oc).abs() / oc.max(0.05));
                    }
                }
            }
            assert!(worst < 0.01, "scene={scene_kind}: {worst}");
            // Verkleinert geladen (Vorschau): schon beim Dekodieren verkleinert,
            // volle Maße bekannt, dieselben Farben wie die volle Fassung
            let small = crate::Source::load(&path, true, None, Some(300)).unwrap();
            assert_eq!(small.image.width, 300);
            assert_eq!((small.full_width, small.full_height), (w * 2, h * 2));
            let full_small = back.image.downscale_to(300);
            for (a, b) in small.image.data.iter().zip(&full_small.data).step_by(37) {
                for c in 0..3 {
                    assert!((a[c] - b[c]).abs() < 0.02 * b[c].max(0.1), "{a:?} {b:?}");
                }
            }
        }
    }

    /// Andere Programme: rawler (wie Adobe) liest das Float-DNG mit denselben
    /// Werten; und eine Super-Auflösung lässt sich später archivieren
    #[test]
    fn float_dng_is_standard_and_can_be_archived() {
        let dir = tempfile::tempdir().unwrap();
        let input = SrInput {
            image: scene(520, 260),
            scene: true,
            kelvin: Some(4800.0),
            highlight_ev: 0.0,
        };
        let path = dir.path().join("a.dng");
        let mut model = |i: Vec<f32>, w: usize, h: usize| nearest(i, w, h);
        write(
            &path,
            &input,
            None,
            &mut model,
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        let ours = crate::Source::load(&path, true, None, None).unwrap();
        let raw = rawler::decode(
            &rawler::rawsource::RawSource::new(&path).unwrap(),
            &Default::default(),
        )
        .unwrap();
        assert_eq!((raw.width, raw.height, raw.cpp), (1040, 520, 3));
        let rawler::RawImageData::Float(d) = &raw.data else {
            panic!("keine Gleitkommadaten");
        };
        for (i, p) in ours.image.data.iter().enumerate().step_by(997) {
            for c in 0..3 {
                assert!((d[i * 3 + c] - p[c]).abs() < 1e-6, "{i}");
            }
        }
        // Archivieren: verlustbehaftetes DNG, Art der Quelle bleibt
        assert!(!crate::archive::is_archive_file(&path));
        let src = crate::archive::ArchiveSource::from_raw(&path).unwrap();
        let fp = src.fingerprint();
        let archived = dir.path().join("b.dng");
        std::fs::write(&archived, src.encode(None, 90, None).unwrap()).unwrap();
        crate::archive::verify(&archived, &fp).unwrap();
        assert!(crate::archive::is_archive_file(&archived));
    }

    #[test]
    fn cancel_and_size_limits() {
        let dir = tempfile::tempdir().unwrap();
        let input = SrInput {
            image: scene(300, 200),
            scene: true,
            kelvin: None,
            highlight_ev: 0.0,
        };
        let path = dir.path().join("x.tmp");
        let mut model = |i: Vec<f32>, w: usize, h: usize| nearest(i, w, h);
        let cancelled = AtomicBool::new(true);
        assert!(write(&path, &input, None, &mut model, &|_, _| {}, &cancelled).is_err());
        // Falsche Ausgabegröße des Modells wird erkannt
        let mut broken = |_: Vec<f32>, _: usize, _: usize| Ok(vec![0.0; 10]);
        assert!(
            write(
                &path,
                &input,
                None,
                &mut broken,
                &|_, _| {},
                &AtomicBool::new(false)
            )
            .is_err()
        );
    }

    /// Die Bearbeitung der vergrößerten Fassung: Eingerechnetes fällt weg
    #[test]
    fn result_params_drop_what_is_baked_in() {
        let mut p = crate::DevelopParams {
            exposure: 0.5,
            lens_correction: true,
            denoise: Some(crate::params::DenoiseRef {
                id: "1-dn-abc".into(),
                amount: 80.0,
            }),
            ..Default::default()
        };
        p.repairs.push(Default::default());
        let r = params_for_result(&p);
        assert!(r.denoise.is_none() && r.repairs.is_empty() && !r.lens_correction);
        assert_eq!(r.exposure, 0.5);
    }

    // --- Zuschnitt ---------------------------------------------------------

    struct OneMask(&'static str, std::sync::Arc<GrayMask>);

    impl crate::MaskSource for OneMask {
        fn get(&self, id: &str) -> Option<std::sync::Arc<GrayMask>> {
            (id == self.0).then(|| self.1.clone())
        }
    }

    fn raster(image: ImageF32) -> crate::Source {
        crate::Source {
            kind: crate::SourceKind::Raster,
            full_width: image.width,
            full_height: image.height,
            image,
            lens: None,
            as_shot_kelvin: None,
            highlight_ev: 0.0,
        }
    }

    /// Weiches Testbild: ein Versatz um Bruchteile eines Pixels (Geraderichten)
    /// ändert es kaum
    fn smooth(w: usize, h: usize) -> ImageF32 {
        ImageF32::from_fn(w, h, |x, y| {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            [
                0.05 + 0.5 * u,
                0.1 + 0.4 * v,
                0.2 + 0.15 * (6.0 * u).sin() * (5.0 * v).cos(),
            ]
        })
    }

    /// Masken aller Arten mit eigener Belichtung
    fn masked() -> Vec<crate::params::MaskLayer> {
        use crate::params::{LocalAdjust, MaskLayer, Stroke};
        let layer = |shape: MaskShape, exposure: f32| MaskLayer {
            id: "l".into(),
            name: "l".into(),
            enabled: true,
            shapes: vec![shape],
            adjust: LocalAdjust {
                exposure,
                ..Default::default()
            },
        };
        vec![
            layer(
                MaskShape::Radial {
                    cx: 0.45,
                    cy: 0.4,
                    rx: 0.12,
                    ry: 0.07,
                    angle: 25.0,
                    feather: 0.6,
                    invert: false,
                    subtract: false,
                },
                1.0,
            ),
            layer(
                MaskShape::Linear {
                    x0: 0.3,
                    y0: 0.2,
                    x1: 0.6,
                    y1: 0.7,
                    invert: false,
                    subtract: false,
                },
                -0.7,
            ),
            layer(
                MaskShape::Brush {
                    strokes: vec![Stroke {
                        points: vec![[0.35, 0.45], [0.5, 0.5], [0.55, 0.35]],
                        radius: 0.03,
                        feather: 0.5,
                        opacity: 1.0,
                        erase: false,
                    }],
                    subtract: false,
                },
                0.6,
            ),
            layer(
                MaskShape::Raster {
                    mask_id: "m".into(),
                    kind: "subject".into(),
                    prompt: vec![
                        crate::params::PromptPoint {
                            x: 0.45,
                            y: 0.45,
                            positive: true,
                        },
                        crate::params::PromptPoint {
                            x: 0.95,
                            y: 0.9,
                            positive: false,
                        },
                    ],
                    invert: false,
                    subtract: false,
                },
                0.8,
            ),
        ]
    }

    fn ai_mask() -> GrayMask {
        let (w, h) = (90, 60);
        GrayMask {
            width: w,
            height: h,
            data: (0..w * h)
                .map(|i| {
                    let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
                    (255.0 * (0.5 + 0.5 * (7.0 * x).sin() * (4.0 * y).cos())) as u8
                })
                .collect(),
        }
    }

    /// Kern der Sache: Der Ausschnitt mit umgerechneter Bearbeitung ergibt
    /// dasselbe Bild wie das ganze Foto mit seinem Zuschnitt – gedreht,
    /// gespiegelt, gerade gerichtet und mit Masken jeder Art.
    #[test]
    fn crop_window_renders_the_same_picture() {
        let (w, h) = (360, 240);
        let full = raster(smooth(w, h));
        let mask = std::sync::Arc::new(ai_mask());
        for (rotate, flip, straighten) in [
            (0u8, false, 0.0f32),
            (1, true, 0.0),
            (2, false, 0.0),
            (3, true, 0.0),
            (0, false, 7.0),
            (1, false, -4.0),
            (3, true, 11.0),
        ] {
            let params = crate::DevelopParams {
                rotate,
                flip_horizontal: flip,
                straighten,
                crop: Some(Crop {
                    x: 0.3,
                    y: 0.25,
                    w: 0.33,
                    h: 0.38,
                }),
                masks: masked(),
                ..Default::default()
            };
            let pl = plan(w, h, &params);
            let win = pl
                .window
                .unwrap_or_else(|| panic!("Ausschnitt bei {rotate}/{flip}/{straighten}"));
            assert!(win.width * win.height < w * h * 3 / 4, "{win:?}");
            assert_eq!(pl.input_pixels, win.width * win.height);

            let a = crate::render_with(
                &full,
                &params,
                &crate::RenderOptions {
                    masks: &OneMask("m", mask.clone()),
                    ..Default::default()
                },
            );
            let mut sub = SrInput {
                image: full.image.clone(),
                scene: false,
                kelvin: None,
                highlight_ev: 0.0,
            };
            sub.crop_to(win);
            let sub_mask = GrayMask::from_image(&window_mask(&mask, w, h, win));
            let b = crate::render_with(
                &raster(sub.image),
                &pl.params,
                &crate::RenderOptions {
                    masks: &OneMask("m", std::sync::Arc::new(sub_mask)),
                    ..Default::default()
                },
            );
            let case = format!("Drehung {rotate}, Spiegeln {flip}, Geraderichten {straighten}");
            assert_eq!((a.width, a.height), (b.width, b.height), "{case}");
            assert_eq!(pl.before, (a.width, a.height), "{case}");
            // Ohne Geraderichten liegen die Pixel genau übereinander, mit ihm
            // höchstens um Bruchteile eines Pixels versetzt
            let tol = if straighten == 0.0 { 2e-3 } else { 0.03 };
            let worst = a
                .data
                .iter()
                .zip(&b.data)
                .flat_map(|(p, q)| (0..3).map(move |k| (p[k] - q[k]).abs()))
                .fold(0f32, f32::max);
            assert!(worst < tol, "{case}: Abweichung {worst}");
            // Doppelt so groß wie der Zuschnitt (auf einen Pixel genau)
            let (bw, bh) = pl.before;
            assert!(
                pl.after.0.abs_diff(2 * bw) <= 1 && pl.after.1.abs_diff(2 * bh) <= 1,
                "{case}: {:?}",
                pl.after
            );
        }
    }

    #[test]
    fn whole_photo_without_crop_or_with_perspective() {
        let p = crate::DevelopParams {
            rotate: 1,
            ..Default::default()
        };
        let pl = plan(6000, 4000, &p);
        assert!(pl.window.is_none() && !pl.perspective);
        assert_eq!(
            (pl.before, pl.after, pl.input_pixels),
            ((4000, 6000), (8000, 12000), 24_000_000)
        );

        let crop = Some(Crop {
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.5,
        });
        let persp = crate::DevelopParams {
            crop,
            perspective_vertical: 20.0,
            ..Default::default()
        };
        let pl = plan(6000, 4000, &persp);
        assert!(pl.window.is_none() && pl.perspective);
        assert_eq!((pl.before, pl.after), ((3000, 2000), (6000, 4000)));
        assert_eq!(pl.params.crop, crop, "Zuschnitt bleibt");

        // Fast voller Zuschnitt: lohnt sich nicht, das ganze Foto
        let almost = crate::DevelopParams {
            crop: Some(Crop {
                x: 0.0,
                y: 0.0,
                w: 0.97,
                h: 0.98,
            }),
            ..Default::default()
        };
        assert!(plan(6000, 4000, &almost).window.is_none());

        // Zuschnitt ohne Drehung: genau der Zuschnitt plus Rand, der neue
        // Zuschnitt schneidet nur den Rand ab
        let c = crate::DevelopParams {
            crop,
            ..Default::default()
        };
        let pl = plan(6000, 4000, &c);
        let win = pl.window.unwrap();
        assert_eq!(
            win,
            Window {
                x: 600 - MARGIN,
                y: 400 - MARGIN,
                width: 3000 + 2 * MARGIN,
                height: 2000 + 2 * MARGIN
            }
        );
        assert_eq!(
            (pl.before, pl.after, pl.input_pixels),
            ((3000, 2000), (6000, 4000), win.width * win.height)
        );
        // Klickpunkte außerhalb fallen weg
        let with_masks = crate::DevelopParams {
            crop,
            masks: masked(),
            ..Default::default()
        };
        let pl = plan(6000, 4000, &with_masks);
        let MaskShape::Raster { prompt, .. } = &pl.params.masks[3].shapes[0] else {
            panic!()
        };
        assert_eq!(prompt.len(), 1);
    }

    #[test]
    fn window_mask_keeps_the_values() {
        let m = ai_mask();
        let win = Window {
            x: 120,
            y: 60,
            width: 150,
            height: 90,
        };
        let (w, h) = (360, 240);
        let sub = GrayMask::from_image(&window_mask(&m, w, h, win));
        assert_eq!((sub.width, sub.height), (38, 23));
        for (u, v) in [(0.1, 0.2), (0.5, 0.5), (0.9, 0.7)] {
            let (fu, fv) = (
                (win.x as f32 + u * win.width as f32) / w as f32,
                (win.y as f32 + v * win.height as f32) / h as f32,
            );
            assert!(
                (sub.sample(u, v) - m.sample(fu, fv)).abs() < 0.04,
                "{u} {v}"
            );
        }
    }
}
