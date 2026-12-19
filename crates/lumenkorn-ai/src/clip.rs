//! CLIP-Bild- und Text-Encoder über ONNX Runtime.
//!
//! Erwartete Dateien im Modellordner (Hugging-Face-/transformers.js-Export):
//!
//! | Datei         | Eingänge                                 | Ausgang (Name enthält „embeds“) |
//! |---------------|------------------------------------------|---------------------------------|
//! | `vision.onnx` | `pixel_values` f32 [N, 3, 224, 224]      | `image_embeds` [N, D]           |
//! | `text.onnx`   | `input_ids` i64 [N, 77], opt. `attention_mask` | `text_embeds` [N, D]      |
//! | `vocab.json`, `merges.txt` | BPE-Tokenizer                 |                                 |
//!
//! Ein- und Ausgänge werden über ihre Namen gesucht, nicht über ihre Position –
//! so funktionieren verschiedene Exporte (mit und ohne `last_hidden_state`).

use crate::accel::Model;
use crate::error::{Error, Result};
use crate::tokenizer::{
    CONTEXT_LENGTH, ClipTokenizer, SIGLIP_CONTEXT_LENGTH, SiglipTokenizer, TextTokenizer,
};
use image::DynamicImage;
use image::imageops::FilterType;
use lumenkorn_develop::{i18n::tr_s, tr};
use ort::session::Session;
use ort::value::Tensor;
use rayon::prelude::*;
use std::path::Path;

pub const EMBED_DIM: usize = 512;
const IMAGE_SIZE: u32 = 224;
pub(crate) const MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
pub(crate) const STD: [f32; 3] = [0.268_629_54, 0.261_302_6, 0.275_777_1];

pub const SIGLIP2_EMBED_DIM: usize = 768;
const SIGLIP_MEAN: [f32; 3] = [0.5, 0.5, 0.5];
const SIGLIP_STD: [f32; 3] = [0.5, 0.5, 0.5];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EncoderKind {
    Clip,
    Siglip2,
}

pub struct Clip {
    kind: EncoderKind,
    vision: Model,
    text: Model,
    tokenizer: TextTokenizer,
    vision_in: String,
    vision_out: String,
    text_ids: String,
    text_mask: Option<String>,
    text_out: String,
}

impl Clip {
    /// Lädt das Standard-CLIP-Modell. ONNX Runtime muss vorher mit [`crate::runtime::init`] geladen sein.
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_with_kind(dir, EncoderKind::Clip)
    }

    /// Lädt SigLIP 2 (Pro-Stufe, Apache-2.0, nativ mehrsprachig, 768-dim).
    pub fn load_siglip2(dir: &Path) -> Result<Self> {
        Self::load_with_kind(dir, EncoderKind::Siglip2)
    }

    fn load_with_kind(dir: &Path, kind: EncoderKind) -> Result<Self> {
        if !crate::runtime::is_loaded() {
            return Err(Error::RuntimeMissing);
        }
        for f in ["vision.onnx", "text.onnx"] {
            if !dir.join(f).is_file() {
                return Err(Error::ModelMissing(f.into()));
            }
        }
        let open = |file: &str| crate::accel::open_model(&dir.join(file));
        let mut vision = open("vision.onnx")?;
        let mut text = open("text.onnx")?;
        let (vs, ts) = (vision.inspect(), text.inspect());

        let input_named = |s: &Session, want: &str| {
            s.inputs()
                .iter()
                .find(|i| i.name() == want)
                .map(|i| i.name().to_string())
        };
        let embeds_out = |s: &Session| {
            s.outputs()
                .iter()
                .find(|o| o.name().contains("pooler") || o.name().contains("embeds"))
                .or_else(|| s.outputs().last())
                .or_else(|| s.outputs().first())
                .map(|o| o.name().to_string())
        };

        let vision_in = input_named(vs, "pixel_values")
            .or_else(|| vs.inputs().first().map(|i| i.name().to_string()))
            .ok_or_else(|| {
                Error::ModelFormat(
                    tr_s("Bildmodell ohne Eingang", "Image model without input").into(),
                )
            })?;
        let vision_out = embeds_out(vs).ok_or_else(|| {
            Error::ModelFormat(tr_s("Bildmodell ohne Ausgang", "Image model without output").into())
        })?;
        let text_ids = input_named(ts, "input_ids").ok_or_else(|| {
            Error::ModelFormat(
                tr_s("Textmodell ohne input_ids", "Text model without input_ids").into(),
            )
        })?;
        let text_mask = input_named(ts, "attention_mask");
        let text_out = embeds_out(ts).ok_or_else(|| {
            Error::ModelFormat(tr_s("Textmodell ohne Ausgang", "Text model without output").into())
        })?;

        let tokenizer = match kind {
            EncoderKind::Clip => TextTokenizer::Clip(Box::new(ClipTokenizer::load(dir)?)),
            EncoderKind::Siglip2 => {
                TextTokenizer::Siglip(SiglipTokenizer::load(&dir.join("tokenizer.json"))?)
            }
        };

        Ok(Self {
            kind,
            vision,
            text,
            tokenizer,
            vision_in,
            vision_out,
            text_ids,
            text_mask,
            text_out,
        })
    }

    pub fn is_siglip2(&self) -> bool {
        self.kind == EncoderKind::Siglip2
    }

    /// Rechnet der Bildteil auf der GPU?
    pub fn on_gpu(&self) -> bool {
        self.vision.on_gpu()
    }

    /// L2-normierte Bild-Embeddings.
    pub fn embed_images(&self, images: &[DynamicImage]) -> Result<Vec<Vec<f32>>> {
        if images.is_empty() {
            return Ok(vec![]);
        }
        let (shape, data) = match self.kind {
            EncoderKind::Clip => pixel_values(images),
            EncoderKind::Siglip2 => siglip_pixel_values(images),
        };
        let input = Tensor::from_array((shape, data))?;
        let mut session = self.vision.lock();
        let outputs = session.run(vec![(self.vision_in.as_str(), input.into_dyn())])?;
        let (shape, values) = crate::accel::output_f32(&outputs, &self.vision_out)?;
        split_rows(shape, values, images.len())
    }

    /// L2-normierte Text-Embeddings.
    pub fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        let ctx_len = match self.tokenizer {
            TextTokenizer::Clip(_) => CONTEXT_LENGTH,
            TextTokenizer::Siglip(_) => SIGLIP_CONTEXT_LENGTH,
        };
        let mut ids = Vec::with_capacity(texts.len() * ctx_len);
        let mut mask = Vec::with_capacity(texts.len() * ctx_len);
        for t in texts {
            let (i, m) = match &self.tokenizer {
                TextTokenizer::Clip(tok) => tok.encode_padded(t),
                TextTokenizer::Siglip(tok) => tok.encode_padded(t),
            };
            ids.extend(i);
            mask.extend(m);
        }
        let shape = [texts.len(), ctx_len];
        let mut inputs = vec![(
            self.text_ids.as_str(),
            Tensor::from_array((shape, ids))?.into_dyn(),
        )];
        if let Some(m) = &self.text_mask {
            inputs.push((m.as_str(), Tensor::from_array((shape, mask))?.into_dyn()));
        }
        let mut session = self.text.lock();
        let outputs = session.run(inputs)?;
        let (shape, values) = crate::accel::output_f32(&outputs, &self.text_out)?;
        split_rows(shape, values, texts.len())
    }
}

/// Normiertes Mittel mehrerer Embeddings (Prompt-Ensemble).
pub fn mean_normalized(rows: &[Vec<f32>]) -> Vec<f32> {
    let mut mean = vec![0f32; rows.first().map_or(0, Vec::len)];
    for r in rows {
        for (m, v) in mean.iter_mut().zip(r) {
            *m += v;
        }
    }
    normalize(&mut mean);
    mean
}

/// Eingabe im Format von SigLIP 2: 224×224 bilinear, (p/255 − 0,5) / 0,5.
fn siglip_pixel_values(images: &[DynamicImage]) -> ([usize; 4], Vec<f32>) {
    let px = (IMAGE_SIZE * IMAGE_SIZE) as usize;
    let mut data = vec![0f32; images.len() * 3 * px];
    let scale: [f32; 3] = std::array::from_fn(|c| 1.0 / (255.0 * SIGLIP_STD[c]));
    let bias: [f32; 3] = std::array::from_fn(|c| -SIGLIP_MEAN[c] / SIGLIP_STD[c]);
    data.par_chunks_mut(3 * px)
        .zip(images.par_iter())
        .for_each(|(out, img)| {
            let rgb = img
                .resize_exact(IMAGE_SIZE, IMAGE_SIZE, FilterType::Triangle)
                .to_rgb8();
            for (i, p) in rgb.pixels().enumerate() {
                for c in 0..3 {
                    out[c * px + i] = p[c] as f32 * scale[c] + bias[c];
                }
            }
        });
    let shape = [images.len(), 3, IMAGE_SIZE as usize, IMAGE_SIZE as usize];
    (shape, data)
}

/// Eingabe im Format von CLIP (und BioCLIP): je Bild 224 × 224, normiert,
/// Kanäle hintereinander ([N, 3, 224, 224]).
pub(crate) fn pixel_values(images: &[DynamicImage]) -> ([usize; 4], Vec<f32>) {
    let px = (IMAGE_SIZE * IMAGE_SIZE) as usize;
    let mut data = vec![0f32; images.len() * 3 * px];
    // Normierung als p * scale + bias statt (p/255 - MEAN)/STD je Wert
    let scale: [f32; 3] = std::array::from_fn(|c| 1.0 / (255.0 * STD[c]));
    let bias: [f32; 3] = std::array::from_fn(|c| -MEAN[c] / STD[c]);
    // Bilder parallel: Verkleinern und Normieren sind der teure Teil
    data.par_chunks_mut(3 * px)
        .zip(images.par_iter())
        .for_each(|(out, img)| {
            let rgb = preprocess(img);
            for (i, p) in rgb.pixels().enumerate() {
                for c in 0..3 {
                    out[c * px + i] = p[c] as f32 * scale[c] + bias[c];
                }
            }
        });
    let shape = [images.len(), 3, IMAGE_SIZE as usize, IMAGE_SIZE as usize];
    (shape, data)
}

/// Kürzere Seite auf 224, dann mittig zuschneiden (wie der CLIP-Preprocessor).
fn preprocess(img: &DynamicImage) -> image::RgbImage {
    let (w, h) = (img.width().max(1), img.height().max(1));
    let scale = IMAGE_SIZE as f32 / w.min(h) as f32;
    let nw = ((w as f32 * scale).round() as u32).max(IMAGE_SIZE);
    let nh = ((h as f32 * scale).round() as u32).max(IMAGE_SIZE);
    let resized = img.resize_exact(nw, nh, FilterType::CatmullRom);
    let x = (nw - IMAGE_SIZE) / 2;
    let y = (nh - IMAGE_SIZE) / 2;
    resized.crop_imm(x, y, IMAGE_SIZE, IMAGE_SIZE).to_rgb8()
}

pub(crate) fn split_rows(shape: &[i64], values: &[f32], n: usize) -> Result<Vec<Vec<f32>>> {
    let dim = *shape
        .last()
        .ok_or_else(|| Error::ModelFormat(tr_s("leerer Ausgang", "empty output").into()))?;
    // `dim` darf weder null noch negativ sein (chunks_exact(0) wäre ein Panic)
    let dim = usize::try_from(dim).unwrap_or(0);
    if shape.len() != 2 || dim == 0 || values.len() != n * dim {
        return Err(Error::ModelFormat(tr!(
            "unerwartete Ausgabeform {shape:?}",
            "unexpected output shape {shape:?}"
        )));
    }
    Ok(values
        .chunks_exact(dim)
        .map(|r| {
            let mut v = r.to_vec();
            normalize(&mut v);
            v
        })
        .collect())
}

pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

/// Skalarprodukt. Streng sequentielles Aufsummieren lässt sich nicht
/// vektorisieren (f32-Addition ist nicht assoziativ); 16 Teilsummen über
/// 16er-Blöcke erlauben dem Compiler SIMD – semantische Suche über
/// 50 000 × 512 ≈ 3,4× schneller. Ergebnis gleich bis auf Rundung.
/// Wie `zip`: bei ungleichen Längen zählt die kürzere.
#[inline]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    const LANES: usize = 16;
    let n = a.len().min(b.len());
    let (a, b) = (&a[..n], &b[..n]);
    let mut acc = [0f32; LANES];
    let (ca, cb) = (a.chunks_exact(LANES), b.chunks_exact(LANES));
    let (ra, rb) = (ca.remainder(), cb.remainder());
    for (x, y) in ca.zip(cb) {
        for i in 0..LANES {
            acc[i] += x[i] * y[i];
        }
    }
    let tail: f32 = ra.iter().zip(rb).map(|(x, y)| x * y).sum();
    acc.iter().sum::<f32>() + tail
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Referenz in f64, sequentiell
    fn dot_f64(a: &[f32], b: &[f32]) -> f64 {
        a.iter().zip(b).map(|(x, y)| *x as f64 * *y as f64).sum()
    }

    fn rng(seed: &mut u64) -> f32 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 40) as f32 / 16_777_216.0 - 0.5
    }

    #[test]
    fn dot_matches_f64_reference() {
        let mut s = 7u64;
        // verschiedene Längen inkl. Rest < 16 und ungleich lange Eingaben
        for len in [0, 1, 2, 15, 16, 17, 31, 100, 512, 513] {
            let mut a: Vec<f32> = (0..len).map(|_| rng(&mut s)).collect();
            let mut b: Vec<f32> = (0..len).map(|_| rng(&mut s)).collect();
            normalize(&mut a);
            normalize(&mut b);
            let r = dot_f64(&a, &b);
            assert!((dot(&a, &b) as f64 - r).abs() < 1e-6, "len {len}");
            // alte sequentielle Variante liegt im selben Toleranzband
            let seq: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
            assert!((dot(&a, &b) - seq).abs() < 2e-6, "len {len}");
            let short = &b[..len / 2];
            assert!((dot(&a, short) as f64 - dot_f64(&a, short)).abs() < 1e-6);
        }
        // exakte Fälle (Schwellen der Tests): ganzzahlige Produkte bleiben exakt
        assert_eq!(dot(&[1.0, 0.0], &[0.6, 0.8]), 0.6);
        assert_eq!(dot(&[1.0; 512], &[0.5; 512]), 256.0);
    }

    #[test]
    fn ranking_matches_reference() {
        // Rangfolge über 2000 normierte 512er-Vektoren wie mit f64-Referenz,
        // abgesehen von Paaren, deren Abstand unterhalb der Rundung liegt.
        let mut s = 42u64;
        let mut q: Vec<f32> = (0..EMBED_DIM).map(|_| rng(&mut s)).collect();
        normalize(&mut q);
        let rows: Vec<Vec<f32>> = (0..2000)
            .map(|_| {
                let mut v: Vec<f32> = (0..EMBED_DIM).map(|_| rng(&mut s)).collect();
                normalize(&mut v);
                v
            })
            .collect();
        let mut fast: Vec<(usize, f32)> = rows.iter().map(|r| dot(&q, r)).enumerate().collect();
        fast.sort_by(|a, b| b.1.total_cmp(&a.1));
        let reference: Vec<f64> = rows.iter().map(|r| dot_f64(&q, r)).collect();
        for w in fast.windows(2) {
            let (i, j) = (w[0].0, w[1].0);
            assert!(reference[i] >= reference[j] - 1e-6);
        }
    }
}
