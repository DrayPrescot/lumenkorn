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

use crate::archive::{ArchiveInfo, Encoding};
use crate::color::{linear_to_srgb, srgb_to_linear};
use crate::dng::{FLOAT_TILE, FloatParts, FloatTileWriter, encode_float_tile};
use crate::error::{Error, Result};
use crate::i18n::tr_s;
use crate::image_f32::ImageF32;
use crate::output::ExportMeta;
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
}

/// Bearbeitung für die vergrößerte Fassung: Rauschreduzierung, Reparaturen
/// und Objektivkorrektur stecken schon darin, alles andere gilt weiter
/// (Masken und Zuschnitt sind normiert und passen auf jede Größe).
pub fn params_for_result(params: &crate::DevelopParams) -> crate::DevelopParams {
    let mut p = params.clone();
    p.denoise = None;
    p.repairs.clear();
    p.lens_correction = false;
    p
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
}
