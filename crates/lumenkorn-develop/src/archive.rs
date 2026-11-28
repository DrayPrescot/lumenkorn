//! Archivieren: Fotos stark verkleinern, ohne dass sich ihre Bearbeitung ändert.
//!
//! - **RAW** (auch DNG) und lineare EXR aus dem Zusammenfügen werden zu einem
//!   verlustbehafteten DNG ([`crate::dng`]) mit genau dem Bild, das
//!   [`crate::Source::load`] aus der Datei liest: entwickelt bis zum linearen
//!   Rec.709 (in der Datei als Rec.2020), mit Eingangsschärfung, in Sensorlage.
//!   Was sonst aus dem RAW käme – Objektivprofil, Kamera-Weißabgleich,
//!   Lichterschutz –, steht in `DNGPrivateData`. Beim Laden liefert [`decode`]
//!   diese Fassung zurück, ohne erneute Entwicklung oder Schärfung: Die
//!   Bearbeitung wirkt wie vorher und bleibt einstellbar. 8 Bit je Kanal mit
//!   einer Kennlinie aus sRGB-Kurve und weicher Schulter bis zur hellsten
//!   Stelle (siehe `Curve`): Mitteltöne bekommen fast so viele Stufen wie in
//!   einem JPEG, die Lichter über Weiß etwas weniger. Andere Programme lesen
//!   die Datei wie jedes verlustbehaftete DNG.
//! - **JPEG** wird neu komprimiert (progressiv, optimierte Tabellen), die
//!   Metadaten-Segmente (EXIF, XMP, Farbprofil, IPTC) bleiben unverändert, das
//!   Bild behält seine Lage.
//! - **PNG, TIFF, WebP** werden zu JPEG: aufgerichtet, mit den Metadaten aus dem
//!   Katalog und dem Farbprofil der Datei. Mit Transparenz bleiben sie, wie sie
//!   sind.
//!
//! Ob sich das lohnt und was mit Katalog und Originaldatei geschieht,
//! entscheidet `src-tauri/src/archive.rs`.

use crate::color::{linear_to_srgb, srgb_to_linear};
use crate::dng::{MAX_PEAK, REC709_TO_REC2020, XYZ_TO_REC2020, mul};
use crate::error::{Error, Result};
use crate::i18n::tr_s;
use crate::image_f32::ImageF32;
use crate::lens::LensProfile;
use crate::output::ExportMeta;
use image::{DynamicImage, RgbImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Kennung am Anfang von `DNGPrivateData` (Programmname, Nullbyte, Inhalt)
pub(crate) const PRIVATE_TAG: &[u8] = b"Lumenkorn Archiv\0";
/// Mehr Angaben schreibt Lumenkorn nie (das Objektivprofil hat wenige hundert
/// Werte); was mehr behauptet, wird nicht gelesen
const MAX_INFO: usize = 1 << 20;
const VERSION: u32 = 1;
/// So viele Pixel dürfen über der Spitze liegen und werden abgeschnitten
/// (heiße Pixel, winzige Glanzlichter): Ein einzelnes Pixel bei 16 nähme
/// sonst allen anderen Werten Stufen weg.
const CLIP_FRACTION: f64 = 1e-4;
/// Kantenlänge der großen Vorschau (wie beim DNG-Export)
const PREVIEW: u32 = 2560;
/// Größte JPEG-Datei, die zum Neukomprimieren ganz gelesen wird
const MAX_JPEG_FILE: u64 = 512 << 20;
/// So viele Segmente hat kein echtes JPEG vor den Bilddaten
const MAX_SEGMENTS: usize = 1024;

/// Wie stark komprimiert wird
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveQuality {
    /// Kaum Unterschied zum Original, spart weniger
    High,
    /// Für das Auge gleich, deutlich kleiner
    #[default]
    Balanced,
    /// Am kleinsten; bei genauem Hinsehen in feinen Verläufen sichtbar
    Small,
}

impl ArchiveQuality {
    /// JPEG-Qualität für Rasterbilder
    pub fn jpeg(self) -> u8 {
        match self {
            ArchiveQuality::High => 90,
            ArchiveQuality::Balanced => 85,
            ArchiveQuality::Small => 78,
        }
    }
    /// JPEG-Qualität der DNG-Kacheln (volle Farbauflösung: die Bearbeitung
    /// verstärkt Farben)
    pub fn dng(self) -> u8 {
        match self {
            ArchiveQuality::High => 95,
            ArchiveQuality::Balanced => 90,
            ArchiveQuality::Small => 85,
        }
    }
}

/// Wie die Bilddaten im DNG stehen
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Encoding {
    /// Archiv: 8 Bit je Kanal in JPEG-Kacheln, Kennlinie [`Curve`], Rec.2020
    #[default]
    Curve8,
    /// Verlustfrei (Super-Auflösung): 16-Bit-Gleitkomma, lineares Rec.709
    /// ([`crate::dng::FloatTileWriter`])
    Float16,
}

fn yes() -> bool {
    true
}

/// Was in `DNGPrivateData` eines archivierten RAWs (bzw. einer
/// Super-Auflösung) steht
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveInfo {
    pub version: u32,
    #[serde(default)]
    pub encoding: Encoding,
    /// Szenenbezogen (RAW, lineares EXR), sonst ein für die Anzeige
    /// gerendertes Bild, das Lumenkorn wie ein JPEG entwickelt
    #[serde(default = "yes")]
    pub scene: bool,
    pub width: usize,
    pub height: usize,
    /// Szenenwert, der dem größten Code entspricht (≥ 1)
    pub peak: f32,
    /// EXIF-Ausrichtung des RAWs (die Daten liegen in Sensorlage)
    pub orientation: u16,
    /// Farbtemperatur des Kamera-Weißabgleichs
    pub kelvin: Option<f32>,
    /// Lichterschutz der Kamera in Blendenstufen
    pub highlight_ev: f32,
    /// Objektivprofil in Sensorlage
    pub lens: Option<LensProfile>,
}

impl ArchiveInfo {
    /// Aus einer Datei gelesen: nur mit vernünftigen Werten verwenden
    fn plausible(&self) -> bool {
        self.version == VERSION
            && (1..=200_000).contains(&self.width)
            && (1..=200_000).contains(&self.height)
            && self.peak.is_finite()
            && (1.0..=MAX_PEAK).contains(&self.peak)
            && (1..=8).contains(&self.orientation)
            && self
                .kelvin
                .is_none_or(|k| k.is_finite() && (1000.0..=50_000.0).contains(&k))
            && self.highlight_ev.is_finite()
            && (-10.0..=10.0).contains(&self.highlight_ev)
            && self.lens.as_ref().is_none_or(LensProfile::plausible)
    }
}

/// Kennlinie der gespeicherten Codes: erst eine weiche Schulter
/// `v = x / (1 + b·x)` mit `b = (P − 1) / P`, die die Spitze `P` auf 1 bringt
/// und dunkle Werte fast unverändert lässt, dann die sRGB-Kurve auf 0…255.
/// Anders als `sRGB(x / P)` (DNG-Export) verlieren Mitteltöne und Schatten so
/// kaum Stufen, wenn das Bild Lichter über Weiß hat, und die Schrittweite
/// ändert sich nirgends sprunghaft. Bei `P` = 4: Mittelgrau rund 2,2 %, Weiß
/// 2 %, zwei Blenden darüber 3,6 % je Stufe.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Curve {
    peak: f32,
    b: f32,
}

impl Curve {
    fn new(peak: f32) -> Self {
        let peak = peak.clamp(1.0, MAX_PEAK);
        Self {
            peak,
            b: (peak - 1.0) / peak,
        }
    }

    fn peak(&self) -> f32 {
        self.peak
    }

    /// Szenenwert (≥ 0) → Code 0…255, ungerundet
    fn encode(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, self.peak);
        255.0 * linear_to_srgb(x / (1.0 + self.b * x))
    }

    /// Code → Szenenwert
    fn decode(&self, c: f32) -> f32 {
        let v = srgb_to_linear(c / 255.0);
        // Bei Code 255 ist v = 1, und 1 − b = 1/P
        (v / (1.0 - self.b * v)).min(self.peak)
    }

    /// Linearisierung für das DNG (0…65535 = 0…Spitze)
    fn table(&self) -> Vec<u16> {
        let peak = self.peak();
        (0..256)
            .map(|c| {
                (self.decode(c as f32) / peak * 65535.0)
                    .round()
                    .clamp(0.0, 65535.0) as u16
            })
            .collect()
    }
}

/// Ein RAW (oder lineares EXR), wie Lumenkorn es vor dem Aufrichten sieht – das,
/// was ins Archiv-DNG kommt.
pub struct ArchiveSource {
    /// Lineares Rec.709 in Sensorlage
    pub(crate) image: ImageF32,
    /// Szenenbezogen; `false` nur bei einer Super-Auflösung eines Rasterbilds
    pub(crate) scene: bool,
    /// EXIF-Ausrichtung laut Datei
    pub(crate) orientation: u16,
    /// Objektivprofil in Sensorlage
    pub(crate) lens: Option<LensProfile>,
    pub(crate) kelvin: Option<f32>,
    pub(crate) highlight_ev: f32,
}

/// Kleines, aufgerichtetes Abbild des Ausgangsbildes und der Angaben, die beim
/// Laden des Archivs wieder herauskommen müssen ([`verify`])
pub struct Fingerprint {
    small: ImageF32,
    scene: bool,
    full: (usize, usize),
    lens: Option<LensProfile>,
    kelvin: Option<f32>,
    highlight_ev: f32,
}

/// Kantenlänge des Abbilds zum Prüfen
const FINGERPRINT_EDGE: usize = 64;

impl ArchiveSource {
    /// RAW (auch DNG) in voller Auflösung, wie [`crate::Source::load`] es liest.
    pub fn from_raw(path: &Path) -> Result<Self> {
        crate::source::decode_for_archive(path)
    }

    /// Lineares, szenenbezogenes EXR (Ergebnis von HDR, Panorama, Focus
    /// Stacking). `None`, wenn es für die Anzeige gerendert ist – das bleibt ein
    /// Rasterbild.
    pub fn from_exr(path: &Path) -> Result<Option<Self>> {
        let (image, scene) = crate::exr_io::read(path)?;
        Ok(scene.then_some(Self {
            image,
            scene: true,
            orientation: 1,
            lens: None,
            kelvin: None,
            highlight_ev: 0.0,
        }))
    }

    pub fn fingerprint(&self) -> Fingerprint {
        let small = crate::geometry::apply_exif_orientation(
            self.image.downscale_to(FINGERPRINT_EDGE),
            self.orientation,
        );
        let (w, h) = (self.image.width, self.image.height);
        Fingerprint {
            small,
            scene: self.scene,
            full: if (5..=8).contains(&self.orientation) {
                (h, w)
            } else {
                (w, h)
            },
            lens: self.lens.clone().map(|l| l.oriented(self.orientation)),
            kelvin: self.kelvin,
            highlight_ev: self.highlight_ev,
        }
    }

    /// Das Archiv-DNG. `preview`: eingebettete Vorschau des Originals in
    /// Sensorlage (wird verkleinert); ohne wird sie mit Standardeinstellungen
    /// entwickelt. `meta`: EXIF und XMP für andere Programme.
    pub fn encode(
        &self,
        preview: Option<&DynamicImage>,
        quality: u8,
        meta: Option<&ExportMeta>,
    ) -> Result<Vec<u8>> {
        let (w, h) = (self.image.width, self.image.height);
        if w == 0 || h == 0 {
            return Err(Error::Params("leeres Bild".into()));
        }
        let curve = Curve::new(peak_of(&self.image));
        let mut codes = vec![0u8; w * h * 3];
        codes
            .par_chunks_mut(3)
            .zip(self.image.data.par_iter())
            .for_each(|(o, c)| {
                let wide = mul(&REC709_TO_REC2020, *c);
                for k in 0..3 {
                    o[k] = (curve.encode(wide[k].max(0.0)) + 0.5) as u8;
                }
            });
        let preview = match preview {
            Some(p) if p.width() > PREVIEW || p.height() > PREVIEW => {
                p.thumbnail(PREVIEW, PREVIEW).to_rgb8()
            }
            Some(p) => p.to_rgb8(),
            None => self.render_preview(),
        };
        let info = ArchiveInfo {
            version: VERSION,
            encoding: Encoding::Curve8,
            scene: self.scene,
            width: w,
            height: h,
            peak: curve.peak(),
            orientation: self.orientation,
            kelvin: self.kelvin,
            highlight_ev: self.highlight_ev,
            lens: self.lens.clone(),
        };
        let mut private = PRIVATE_TAG.to_vec();
        private.extend(serde_json::to_vec(&info).map_err(|e| Error::Params(e.to_string()))?);
        crate::dng::assemble(&crate::dng::Parts {
            width: w,
            height: h,
            codes: &codes,
            quality,
            optimize: true,
            table: curve.table(),
            baseline_ev: curve.peak().log2(),
            matrix: XYZ_TO_REC2020,
            developed: !self.scene,
            orientation: self.orientation,
            preview: &preview,
            private: Some(private),
            meta,
        })
    }

    /// Vorschau mit Standardeinstellungen, in Sensorlage (wie die Daten)
    fn render_preview(&self) -> RgbImage {
        let small = self.image.downscale_to(PREVIEW as usize);
        let src = crate::Source {
            kind: if self.scene {
                crate::SourceKind::Raw
            } else {
                crate::SourceKind::Raster
            },
            full_width: small.width,
            full_height: small.height,
            image: small,
            lens: self.lens.clone().map(std::sync::Arc::new),
            as_shot_kelvin: self.kelvin,
            highlight_ev: self.highlight_ev,
        };
        crate::output::to_rgb8(&crate::render(&src, &crate::DevelopParams::default()))
    }
}

/// Spitze für die Kennlinie: höchster Kanalwert (in Rec.2020), über dem
/// höchstens [`CLIP_FRACTION`] der Pixel liegen; zwischen 1 und [`MAX_PEAK`].
fn peak_of(img: &ImageF32) -> f32 {
    // Feine Klassen über Weiß: 1/32 Blende bis zur größten Spitze
    const PER_STOP: usize = 32;
    let bins = PER_STOP * MAX_PEAK.log2() as usize;
    let hist = img
        .data
        .par_chunks(4096)
        .fold(
            || vec![0u64; bins + 1],
            |mut h, chunk| {
                for c in chunk {
                    let v = mul(&REC709_TO_REC2020, *c)
                        .into_iter()
                        .fold(0.0f32, f32::max);
                    if v > 1.0 && v.is_finite() {
                        let b = (v.log2() * PER_STOP as f32) as usize;
                        h[b.min(bins)] += 1;
                    }
                }
                h
            },
        )
        .reduce(
            || vec![0u64; bins + 1],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                a
            },
        );
    let allowed = (img.data.len() as f64 * CLIP_FRACTION) as u64;
    // Von oben: Wie viele Pixel liegen über der Oberkante von Klasse `b`?
    let mut above = 0u64;
    for b in (0..=bins).rev() {
        if above + hist[b] > allowed {
            let edge = (b + 1) as f32 / PER_STOP as f32;
            return edge.exp2().clamp(1.0, MAX_PEAK);
        }
        above += hist[b];
    }
    1.0
}

/// Angaben eines archivierten RAWs, falls `buf` eins ist
pub(crate) fn read_info(buf: &[u8]) -> Option<ArchiveInfo> {
    let tiff = crate::lens::Tiff::new(buf)?;
    let ifd0 = *tiff.ifds().first()?;
    let json = tiff.bytes(ifd0, 50740)?.strip_prefix(PRIVATE_TAG)?;
    if json.len() > MAX_INFO {
        return None;
    }
    let info: ArchiveInfo = serde_json::from_slice(json).ok()?;
    info.plausible().then_some(info)
}

/// Ist die Datei ein archiviertes RAW (verlustbehaftet; eine verlustfreie
/// Super-Auflösung lässt sich noch archivieren)? Liest nur den Anfang (die
/// Verzeichnisse stehen vorn).
pub fn is_archive_file(path: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(4 << 20).read_to_end(&mut head))
        .is_ok()
        && read_info(&head).is_some_and(|i| i.encoding == Encoding::Curve8)
}

/// Bild eines archivierten RAWs: lineares Rec.709 in Sensorlage, genau die
/// gespeicherte Fassung.
/// `max_edge`: nur fürs verlustfreie Float-DNG, siehe [`decode_float`].
pub(crate) fn decode(
    file: &rawler::rawsource::RawSource,
    info: &ArchiveInfo,
    max_edge: Option<usize>,
) -> Result<ImageF32> {
    if info.encoding == Encoding::Float16 {
        return decode_float(file.buf(), info, max_edge);
    }
    let raw = rawler::decode(file, &rawler::decoders::RawDecodeParams::default())?;
    let (w, h) = (info.width, info.height);
    if raw.width != w || raw.height != h || raw.cpp != 3 {
        return Err(Error::Raw(
            tr_s(
                "Archiviertes RAW: Bilddaten passen nicht zu den Angaben",
                "Archived raw: image data does not match its description",
            )
            .into(),
        ));
    }
    let curve = Curve::new(info.peak);
    let peak = curve.peak();
    // rawler liefert die Werte der Linearisierung. Über die Tabelle zurück zum
    // Code und dann genau umrechnen (die 16-Bit-Tabelle rundet ganz unten grob).
    let table = curve.table();
    let mut code_of = vec![u16::MAX; 65536];
    for (c, v) in table.iter().enumerate().rev() {
        code_of[*v as usize] = c as u16;
    }
    let values: Vec<f32> = (0..256).map(|c| curve.decode(c as f32)).collect();
    let value = |u: u16| match code_of[u as usize] {
        u16::MAX => u as f32 / 65535.0 * peak,
        c => values[c as usize],
    };
    let to709 = invert(&REC709_TO_REC2020);
    let data: Vec<[f32; 3]> = match &raw.data {
        rawler::RawImageData::Integer(d) if d.len() == w * h * 3 => d
            .par_chunks_exact(3)
            .map(|p| mul(&to709, [value(p[0]), value(p[1]), value(p[2])]))
            .collect(),
        rawler::RawImageData::Float(d) if d.len() == w * h * 3 => d
            .par_chunks_exact(3)
            .map(|p| mul(&to709, [p[0] * peak, p[1] * peak, p[2] * peak]))
            .collect(),
        _ => {
            return Err(Error::Raw(
                tr_s(
                    "Archiviertes RAW: unerwartetes Datenformat",
                    "Archived raw: unexpected data format",
                )
                .into(),
            ));
        }
    };
    Ok(ImageF32 {
        width: w,
        height: h,
        data,
    })
}

/// Größte Kachelzahl, die gelesen wird (bei 512er-Kacheln gut 1 Gigapixel)
const MAX_FLOAT_TILES: usize = 1 << 12;

/// Verlustfreies Float-DNG ([`crate::dng::FloatTileWriter`]) lesen: genau das
/// Format, das Lumenkorn schreibt, sonst ein Fehler. Alle Angaben der Datei
/// werden geprüft, bevor Speicher angelegt wird. Mit `max_edge` wird schon beim
/// Lesen um einen ganzzahligen Faktor verkleinert (Blockmittel), sodass die
/// lange Kante mindestens `max_edge` bleibt – für Vorschauen liegt so nie das
/// ganze Bild in Gleitkomma im Speicher.
fn decode_float(buf: &[u8], info: &ArchiveInfo, max_edge: Option<usize>) -> Result<ImageF32> {
    use crate::dng::{FLOAT_TILE, decode_float_tile};
    let bad = || {
        Error::Raw(
            tr_s(
                "Super-Auflösung: unerwarteter Aufbau der Datei",
                "Super resolution: unexpected file layout",
            )
            .into(),
        )
    };
    let (w, h) = (info.width, info.height);
    let k = max_edge
        .filter(|m| *m > 0)
        .map_or(1, |m| (w.max(h) / m).max(1));
    if !crate::raster::dims_allowed(w.div_ceil(k), h.div_ceil(k), 12) {
        return Err(Error::Image(crate::raster::insufficient_memory()));
    }
    let tiff = crate::lens::Tiff::new(buf).ok_or_else(bad)?;
    let (tx, ty) = (w.div_ceil(FLOAT_TILE), h.div_ceil(FLOAT_TILE));
    let ifd = tiff
        .ifds()
        .into_iter()
        .find(|i| {
            tiff.uint(*i, 254) == Some(0)
                && tiff.uint(*i, 256) == Some(w as u32)
                && tiff.uint(*i, 257) == Some(h as u32)
        })
        .ok_or_else(bad)?;
    let fits = tiff.uint(ifd, 259) == Some(8)
        && tiff.uint(ifd, 317) == Some(34894)
        && tiff.uint(ifd, 277) == Some(3)
        && tiff.uints(ifd, 258, 3) == Some(vec![16; 3])
        && tiff.uints(ifd, 339, 3) == Some(vec![3; 3])
        && tiff.uint(ifd, 322) == Some(FLOAT_TILE as u32)
        && tiff.uint(ifd, 323) == Some(FLOAT_TILE as u32)
        && tx * ty <= MAX_FLOAT_TILES;
    if !fits {
        return Err(bad());
    }
    let offsets = tiff.uints(ifd, 324, MAX_FLOAT_TILES).ok_or_else(bad)?;
    let counts = tiff.uints(ifd, 325, MAX_FLOAT_TILES).ok_or_else(bad)?;
    if offsets.len() != tx * ty || counts.len() != tx * ty {
        return Err(bad());
    }
    let tiles: Vec<&[u8]> = offsets
        .iter()
        .zip(&counts)
        .map(|(o, c)| buf.get(*o as usize..(*o as usize).checked_add(*c as usize)?))
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    if k > 1 {
        return decode_float_shrunk(&tiles, w, h, k);
    }
    let mut data = vec![[0f32; 3]; w * h];
    // Je Kachelzeile ein Band; die Bänder parallel
    data.par_chunks_mut(w * FLOAT_TILE)
        .enumerate()
        .try_for_each(|(row, band)| -> Result<()> {
            let rows = band.len() / w;
            for col in 0..tx {
                let px = decode_float_tile(tiles[row * tx + col])?;
                let x0 = col * FLOAT_TILE;
                let cols = FLOAT_TILE.min(w - x0);
                for y in 0..rows {
                    band[y * w + x0..y * w + x0 + cols]
                        .copy_from_slice(&px[y * FLOAT_TILE..y * FLOAT_TILE + cols]);
                }
            }
            Ok(())
        })?;
    Ok(ImageF32 {
        width: w,
        height: h,
        data,
    })
}

/// [`decode_float`] mit Verkleinerung um `k`: je Kachelzeile die Kacheln
/// parallel dekodieren, dann ins verkleinerte Bild mitteln
fn decode_float_shrunk(tiles: &[&[u8]], w: usize, h: usize, k: usize) -> Result<ImageF32> {
    use crate::dng::{FLOAT_TILE, decode_float_tile};
    let (tx, ty) = (w.div_ceil(FLOAT_TILE), h.div_ceil(FLOAT_TILE));
    let (ow, oh) = (w.div_ceil(k), h.div_ceil(k));
    let mut sum = vec![[0f32; 3]; ow * oh];
    let mut count = vec![0u32; ow * oh];
    for row in 0..ty {
        let decoded: Vec<Vec<[f32; 3]>> = (0..tx)
            .into_par_iter()
            .map(|col| decode_float_tile(tiles[row * tx + col]))
            .collect::<Result<_>>()?;
        let y0 = row * FLOAT_TILE;
        for (col, px) in decoded.iter().enumerate() {
            let x0 = col * FLOAT_TILE;
            for y in 0..FLOAT_TILE.min(h - y0) {
                let oy = (y0 + y) / k;
                for x in 0..FLOAT_TILE.min(w - x0) {
                    let i = oy * ow + (x0 + x) / k;
                    let p = px[y * FLOAT_TILE + x];
                    for c in 0..3 {
                        sum[i][c] += p[c];
                    }
                    count[i] += 1;
                }
            }
        }
    }
    let data = sum
        .into_iter()
        .zip(count)
        .map(|(s, n)| s.map(|v| v / n.max(1) as f32))
        .collect();
    Ok(ImageF32 {
        width: ow,
        height: oh,
        data,
    })
}

/// Lädt das geschriebene Archiv-DNG so, wie Lumenkorn es später lädt, und
/// vergleicht es mit dem Ausgangsbild: Maße, Lage, Objektivprofil,
/// Weißabgleich, Lichterschutz und ein kleines Abbild.
pub fn verify(path: &Path, expected: &Fingerprint) -> Result<()> {
    fn fail(de: &'static str, en: &'static str) -> Result<()> {
        Err(Error::Raw(format!(
            "{}: {}",
            tr_s(
                "Archivdatei weicht vom Original ab",
                "Archive file differs from the original"
            ),
            tr_s(de, en)
        )))
    }
    let src = crate::Source::load(path, true, None, Some(FINGERPRINT_EDGE))?;
    let kind = if expected.scene {
        crate::SourceKind::Raw
    } else {
        crate::SourceKind::Raster
    };
    if src.kind != kind
        || (src.full_width, src.full_height) != expected.full
        || (src.image.width, src.image.height) != (expected.small.width, expected.small.height)
    {
        return fail("Bildmaße", "image size");
    }
    if src.lens.as_deref() != expected.lens.as_ref() {
        return fail("Objektivprofil", "lens profile");
    }
    if src.as_shot_kelvin != expected.kelvin || src.highlight_ev != expected.highlight_ev {
        return fail(
            "Weißabgleich oder Lichterschutz",
            "white balance or highlight protection",
        );
    }
    // Gemittelte Pixel: Die Kompression rauscht, Lage oder Farben stimmen aber
    // überall oder nirgends
    let peak = MAX_PEAK;
    let mut bad = 0usize;
    let mut n = 0usize;
    for (a, b) in src.image.data.iter().zip(&expected.small.data) {
        for k in 0..3 {
            let (a, b) = (a[k].clamp(0.0, peak), b[k].clamp(0.0, peak));
            n += 1;
            if (a - b).abs() > 0.05 * a.max(b) + 0.004 {
                bad += 1;
            }
        }
    }
    if bad * 50 > n {
        return fail("Bildinhalt", "image content");
    }
    Ok(())
}

/// 3×3-Matrix umkehren
fn invert(m: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let m: [[f64; 3]; 3] = m.map(|r| r.map(f64::from));
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let c =
        |r0: usize, c0: usize, r1: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    let inv = [
        [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
        [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
        [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
    ];
    inv.map(|r| r.map(|v| (v / det) as f32))
}

// ---------------------------------------------------------------------------
// Rasterbilder

/// JPEG neu komprimieren, Metadaten-Segmente unverändert (EXIF mit Lage, XMP,
/// Farbprofil, IPTC); das Bild behält seine Lage. `None`, wenn sich die Datei
/// nicht eignet (CMYK, 12 Bit, verlustfrei oder arithmetisch kodiert).
pub fn recompress_jpeg(path: &Path, quality: u8) -> Result<Option<Vec<u8>>> {
    if std::fs::metadata(path)?.len() > MAX_JPEG_FILE {
        return Ok(None);
    }
    let data = std::fs::read(path)?;
    let Some((segments, components)) = jpeg_segments(&data) else {
        return Ok(None);
    };
    drop(data);
    let img = crate::raster::open(path)?;
    encode_jpeg(&img, components == 1, quality, None, segments)
}

/// Rasterbild (PNG, TIFF, WebP) als JPEG: aufgerichtet nach `orientation`, mit
/// `meta` (EXIF mit Lage 1) und dem Farbprofil der Datei. `None` bei
/// Transparenz oder Maßen über der JPEG-Grenze.
pub fn raster_to_jpeg(
    path: &Path,
    orientation: u16,
    quality: u8,
    meta: Option<&ExportMeta>,
) -> Result<Option<Vec<u8>>> {
    let mut img = crate::raster::open(path)?;
    if !opaque(&img) {
        return Ok(None);
    }
    if let Some(o) = image::metadata::Orientation::from_exif(orientation as u8) {
        img.apply_orientation(o);
    }
    let segments = meta
        .map(crate::embed::jpeg_segments)
        .unwrap_or_default()
        .into_iter()
        .map(|s| (1, s))
        .collect();
    let gray = !img.color().has_color();
    encode_jpeg(
        &img,
        gray,
        quality,
        crate::raster::icc_profile(path),
        segments,
    )
}

/// JPEG fürs Archiv: progressiv, optimierte Huffman-Tabellen, ab Qualität 90
/// volle Farbauflösung (wie beim Export), darunter halbierte. `None` bei Maßen
/// über der JPEG-Grenze.
fn encode_jpeg(
    img: &DynamicImage,
    gray: bool,
    quality: u8,
    icc: Option<Vec<u8>>,
    segments: Segments,
) -> Result<Option<Vec<u8>>> {
    let (w, h) = (img.width(), img.height());
    if w > u16::MAX as u32 || h > u16::MAX as u32 {
        return Ok(None);
    }
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100));
    enc.set_progressive(true);
    enc.set_optimized_huffman_tables(true);
    enc.set_sampling_factor(if quality >= 90 {
        jpeg_encoder::SamplingFactor::F_1_1
    } else {
        jpeg_encoder::SamplingFactor::F_2_2
    });
    if let Some(icc) = icc {
        enc.add_icc_profile(&icc)?;
    }
    for (nr, seg) in segments {
        enc.add_app_segment(nr, seg)?;
    }
    if gray {
        enc.encode(
            img.to_luma8().as_raw(),
            w as u16,
            h as u16,
            jpeg_encoder::ColorType::Luma,
        )?;
    } else {
        enc.encode(
            img.to_rgb8().as_raw(),
            w as u16,
            h as u16,
            jpeg_encoder::ColorType::Rgb,
        )?;
    }
    Ok(Some(out))
}

/// Keine (sichtbare) Transparenz
fn opaque(img: &DynamicImage) -> bool {
    match img {
        DynamicImage::ImageLumaA8(b) => b.pixels().all(|p| p[1] == u8::MAX),
        DynamicImage::ImageRgba8(b) => b.pixels().all(|p| p[3] == u8::MAX),
        DynamicImage::ImageLumaA16(b) => b.pixels().all(|p| p[1] == u16::MAX),
        DynamicImage::ImageRgba16(b) => b.pixels().all(|p| p[3] == u16::MAX),
        DynamicImage::ImageRgba32F(b) => b.pixels().all(|p| p[3] >= 1.0),
        _ => !img.color().has_alpha(),
    }
}

/// APP-Segmente fürs neue JPEG: (Nummer, Inhalt)
type Segments = Vec<(u8, Vec<u8>)>;

/// Segmente, die beim Neukomprimieren mitgehen, und die Zahl der Farbkanäle.
/// `None`, wenn die Datei sich nicht eignet. Bleiben weg: JFIF (schreibt der
/// Encoder), Adobe (Farbumwandlung des alten Encoders), MPF (verweist auf
/// angehängte Bilder, deren Lage sich ändert), Kommentare.
fn jpeg_segments(d: &[u8]) -> Option<(Segments, u8)> {
    if d.get(0..2) != Some(&[0xFF, 0xD8]) {
        return None;
    }
    let mut out = Vec::new();
    let mut components = None;
    let mut pos = 2;
    for _ in 0..MAX_SEGMENTS {
        while d.get(pos) == Some(&0xFF) && d.get(pos + 1) == Some(&0xFF) {
            pos += 1;
        }
        if d.get(pos) != Some(&0xFF) {
            return None;
        }
        let marker = *d.get(pos + 1)?;
        if matches!(marker, 0x01 | 0xD0..=0xD7) {
            pos += 2;
            continue;
        }
        let len = u16::from_be_bytes([*d.get(pos + 2)?, *d.get(pos + 3)?]) as usize;
        if len < 2 {
            return None;
        }
        let body = d.get(pos + 4..pos + 2 + len)?;
        match marker {
            // Baseline, erweitert, progressiv – 8 Bit, Graustufen oder YCbCr
            0xC0..=0xC2 => {
                if body.first() != Some(&8) {
                    return None;
                }
                components = Some(*body.get(5)?);
            }
            // Verlustfrei, hierarchisch, arithmetisch
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            0xDA => break,
            0xE1 if body.starts_with(b"Exif\0\0")
                || body.starts_with(b"http://ns.adobe.com/xap/1.0/\0")
                || body.starts_with(b"http://ns.adobe.com/xmp/extension/\0") =>
            {
                out.push((1, body.to_vec()))
            }
            0xE2 if body.starts_with(b"ICC_PROFILE\0") => out.push((2, body.to_vec())),
            0xED if body.starts_with(b"Photoshop 3.0\0") => out.push((13, body.to_vec())),
            _ => {}
        }
        pos += 2 + len;
    }
    match components? {
        c @ (1 | 3) => Some((out, c)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_round_trips_and_is_monotonic() {
        for peak in [1.0, 1.3, 2.0, 4.0, 16.0] {
            let c = Curve::new(peak);
            let mut last = -1.0;
            for i in 0..256 {
                let v = c.decode(i as f32);
                assert!(v > last || i == 0, "{peak}: {i}");
                assert!((c.encode(v) - i as f32).abs() < 0.01, "{peak}: {i}");
                last = v;
            }
            assert!((c.decode(255.0) - c.peak()).abs() < 1e-3 * c.peak());
            let t = c.table();
            assert!(t.windows(2).all(|w| w[0] <= w[1]));
            assert_eq!(t[255], 65535);
        }
        // Mitteltöne behalten fast alle Stufen, auch mit vier Blenden Lichtern
        assert!(Curve::new(16.0).encode(0.18) > 100.0);
        // Schrittweite je Stufe: Mittelgrau und Weiß fein, nirgends ein Sprung
        let step = |c: &Curve, x: f32| {
            let k = c.encode(x).round();
            c.decode(k + 1.0) / c.decode(k) - 1.0
        };
        for peak in [2.0, 4.0, 16.0] {
            let c = Curve::new(peak);
            assert!(step(&c, 0.18) < 0.026, "{peak}: {}", step(&c, 0.18));
            assert!(step(&c, 1.0) < 0.026, "{peak}: {}", step(&c, 1.0));
            assert!(step(&c, 2.0) < 0.035, "{peak}: {}", step(&c, 2.0));
        }
    }

    #[test]
    fn peak_ignores_a_few_hot_pixels() {
        let mut img = ImageF32::from_fn(200, 200, |x, _| [x as f32 / 100.0; 3]);
        assert!((peak_of(&img) - 2.0).abs() < 0.1, "{}", peak_of(&img));
        img.data[5] = [16.0; 3];
        img.data[7] = [9.0; 3];
        assert!(peak_of(&img) < 2.2);
        let dark = ImageF32::from_fn(50, 50, |_, _| [0.3; 3]);
        assert_eq!(peak_of(&dark), 1.0);
    }

    fn source(orientation: u16) -> ArchiveSource {
        // Verlauf mit Lichtern über Weiß und kräftigen Farben
        let image = ImageF32::from_fn(700, 300, |x, y| {
            let t = x as f32 / 700.0;
            [t * 3.0, 0.02 + 0.5 * (y as f32 / 300.0), 0.2 * (1.0 - t)]
        });
        ArchiveSource {
            image,
            scene: true,
            orientation,
            lens: LensProfile::from_dng(
                Some(&(vec![[1.0, -0.05, 0.01, 0.0]], (0.45, 0.55))),
                Some(([-0.3, 0.05, 0.0, 0.0, 0.0], (0.45, 0.55))),
                1,
            ),
            kelvin: Some(5150.0),
            highlight_ev: 0.7,
        }
    }

    /// Lumenkorn lädt das Archiv-DNG wie das RAW: gleiche Werte, gleiche
    /// Angaben, kein zweites Schärfen
    #[test]
    fn archive_dng_loads_like_the_source() {
        let dir = tempfile::tempdir().unwrap();
        for o in [1u16, 6] {
            let src = source(o);
            let data = src.encode(None, 90, None).unwrap();
            // Kein .dng: Die Zwischendatei beim Archivieren heißt anders
            let path = dir.path().join(format!("a{o}.tmp"));
            std::fs::write(&path, &data).unwrap();
            assert!(is_archive_file(&path));
            verify(&path, &src.fingerprint()).unwrap();
            let back = crate::Source::load(&path, true, None, None).unwrap();
            let want = crate::geometry::apply_exif_orientation(src.image.clone(), o);
            assert_eq!(
                (back.image.width, back.image.height),
                (want.width, want.height)
            );
            assert_eq!(back.as_shot_kelvin, Some(5150.0));
            assert_eq!(back.highlight_ev, 0.7);
            assert_eq!(
                back.lens.as_deref(),
                src.lens.clone().map(|l| l.oriented(o)).as_ref()
            );
            // Einzelne Pixel: JPEG rauscht, im Mittel liegt alles dicht beisammen
            let (mut err, mut n) = (0.0f64, 0usize);
            for (a, b) in back.image.data.iter().zip(&want.data) {
                for k in 0..3 {
                    err += ((a[k] - b[k]).abs() / (b[k].abs() + 0.02)) as f64;
                    n += 1;
                }
            }
            assert!(err / (n as f64) < 0.02, "o={o}: {}", err / n as f64);
        }
    }

    /// Echte RAWs aus `LUMENKORN_TEST_RAW`: Das Archiv-DNG besteht die Prüfung,
    /// ist deutlich kleiner, und eine kräftige Bearbeitung sieht auf beiden
    /// Fassungen gleich aus
    #[test]
    fn real_raws_keep_their_look() {
        let Ok(dir) = std::env::var("LUMENKORN_TEST_RAW") else {
            return;
        };
        let out = tempfile::tempdir().unwrap();
        let edit = crate::DevelopParams {
            exposure: 0.7,
            contrast: 20.0,
            highlights: -60.0,
            shadows: 50.0,
            clarity: 20.0,
            vibrance: 25.0,
            ..Default::default()
        };
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension().is_some_and(|e| {
                    [
                        "rw2", "nef", "arw", "cr2", "cr3", "orf", "raf", "pef", "dng",
                    ]
                    .contains(&e.to_ascii_lowercase().to_str().unwrap_or(""))
                })
            })
            .collect();
        files.sort();
        for p in files {
            let src = ArchiveSource::from_raw(&p).unwrap();
            let fp = src.fingerprint();
            let data = src
                .encode(None, ArchiveQuality::Balanced.dng(), None)
                .unwrap();
            drop(src);
            let target = out
                .path()
                .join(p.file_name().unwrap())
                .with_extension("dng");
            std::fs::write(&target, &data).unwrap();
            verify(&target, &fp).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let render = |f: &Path| {
                let s = crate::Source::load(f, true, None, Some(1200)).unwrap();
                crate::output::to_rgb8(&crate::render(&s, &edit))
            };
            let (a, b) = (render(&p), render(&target));
            assert_eq!(a.dimensions(), b.dimensions(), "{}", p.display());
            let mut diffs: Vec<u8> = a
                .as_raw()
                .iter()
                .zip(b.as_raw())
                .map(|(x, y)| x.abs_diff(*y))
                .collect();
            let mean = diffs.iter().map(|d| *d as f64).sum::<f64>() / diffs.len() as f64;
            diffs.sort_unstable();
            let p99 = diffs[diffs.len() * 99 / 100];
            let size = std::fs::metadata(&p).unwrap().len();
            eprintln!(
                "{}: {} → {} KB ({:.0} %), Abweichung bearbeitet: Mittel {mean:.2}, 99 % ≤ {p99}",
                p.file_name().unwrap().to_string_lossy(),
                size / 1000,
                data.len() / 1000,
                100.0 * data.len() as f64 / size as f64
            );
            // Üblich sind im Mittel unter 1,3 Stufen; die Fuji F700 (SuperCCD,
            // um 45° gedrehter Sensor mit viel feiner Pixelstruktur) liegt bei 2,4
            assert!(
                mean < 2.6 && p99 <= 12,
                "{}: Mittel {mean}, 99 % {p99}",
                p.display()
            );
        }
    }

    #[test]
    fn verify_notices_a_different_image() {
        let dir = tempfile::tempdir().unwrap();
        let src = source(1);
        let path = dir.path().join("a.dng");
        std::fs::write(&path, src.encode(None, 90, None).unwrap()).unwrap();
        let mut other = source(1);
        other.image.data.reverse();
        assert!(verify(&path, &other.fingerprint()).is_err());
        let mut other = source(1);
        other.kelvin = None;
        assert!(verify(&path, &other.fingerprint()).is_err());
    }

    /// Nur Lumenkorns eigene Angaben, und nur vernünftige
    #[test]
    fn rejects_foreign_or_broken_private_data() {
        let src = source(1);
        let data = src.encode(None, 85, None).unwrap();
        assert!(read_info(&data).is_some());
        // Normaler DNG-Export: keine Archiv-Angaben
        let plain =
            crate::dng::encode_lossy(crate::dng::DngContent::Scene(&src.image), None).unwrap();
        assert!(read_info(&plain).is_none());
        // Unsinnige Werte
        let mut info = read_info(&data).unwrap();
        info.peak = 1e9;
        assert!(!info.plausible());
        let mut json = serde_json::to_value(read_info(&data).unwrap()).unwrap();
        json["lens"]["knots"] = serde_json::json!([]);
        let info: ArchiveInfo = serde_json::from_value(json).unwrap();
        assert!(!info.plausible());
        assert!(read_info(b"II*\0\x08\0\0\0\xff\xff").is_none());
    }

    /// Die Verzeichnisse stehen vorn: Maße findet auch, wer nur den Anfang liest
    #[test]
    fn directories_come_first() {
        let src = source(1);
        let data = src.encode(None, 90, None).unwrap();
        let frames = crate::tiff_dims::frames(&data[..64 * 1024]);
        assert!(
            frames
                .iter()
                .any(|f| f.subfile == 0 && (f.width, f.height) == (700, 300)),
            "{frames:?}"
        );
    }

    fn jpeg_file(dir: &Path, quality: u8, exif_orientation: Option<u16>) -> std::path::PathBuf {
        let img = image::RgbImage::from_fn(400, 300, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x * y) % 251) as u8])
        });
        let mut enc_out = Vec::new();
        let mut enc = jpeg_encoder::Encoder::new(&mut enc_out, quality);
        if let Some(o) = exif_orientation {
            let meta = ExportMeta {
                camera: Some("Testkamera".into()),
                ..Default::default()
            };
            // EXIF mit Lage: Lumenkorns Segment, Lage danach gesetzt
            let mut seg = crate::embed::jpeg_segments(&meta).remove(0);
            // Orientation steht als SHORT im IFD0 – im Testsegment suchen und ersetzen
            let pos = seg
                .windows(4)
                .position(|w| w == [0x12, 0x01, 0x03, 0x00])
                .unwrap();
            seg[pos + 8..pos + 10].copy_from_slice(&o.to_le_bytes());
            enc.add_app_segment(1, seg).unwrap();
        }
        enc.add_icc_profile(&[7u8; 300]).unwrap();
        enc.encode(img.as_raw(), 400, 300, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        let p = dir.join(format!("q{quality}.jpg"));
        std::fs::write(&p, enc_out).unwrap();
        p
    }

    /// Kleiner, gleiche Maße, EXIF (mit Lage) und Farbprofil bleiben
    #[test]
    fn recompressed_jpeg_keeps_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let p = jpeg_file(dir.path(), 98, Some(6));
        let before = std::fs::read(&p).unwrap();
        let after = recompress_jpeg(&p, 85).unwrap().unwrap();
        assert!(
            after.len() < before.len() * 3 / 4,
            "{} → {}",
            before.len(),
            after.len()
        );
        let back = image::load_from_memory(&after).unwrap();
        assert_eq!((back.width(), back.height()), (400, 300));
        let exif = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(&after))
            .unwrap();
        let o = exif
            .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
            .unwrap();
        assert_eq!(o.value.get_uint(0), Some(6));
        assert!(after.windows(12).any(|w| w == b"ICC_PROFILE\0"));
        // Ein einziges JFIF-Segment (vom Encoder)
        assert_eq!(after.windows(5).filter(|w| *w == b"JFIF\0").count(), 1);
    }

    #[test]
    fn unsuitable_jpegs_are_left_alone() {
        // CMYK: vier Kanäle
        let mut d = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x14, 8, 0, 10, 0, 10, 4];
        d.extend([0u8; 12]);
        d.extend([0xFF, 0xDA, 0x00, 0x02]);
        assert!(jpeg_segments(&d).is_none());
        // Verlustfrei
        let d = [0xFF, 0xD8, 0xFF, 0xC3, 0x00, 0x08, 8, 0, 10, 0, 10, 3];
        assert!(jpeg_segments(&d).is_none());
        // Abgeschnitten
        assert!(jpeg_segments(&[0xFF, 0xD8, 0xFF, 0xE1, 0x10, 0x00]).is_none());
        assert!(jpeg_segments(b"kein jpeg").is_none());
    }

    #[test]
    fn raster_becomes_upright_jpeg_unless_transparent() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8 * 6, 90, 30]))
            .save(&png)
            .unwrap();
        let jpg = raster_to_jpeg(&png, 6, 85, Some(&ExportMeta::default()))
            .unwrap()
            .unwrap();
        let back = image::load_from_memory(&jpg).unwrap();
        assert_eq!((back.width(), back.height()), (20, 40), "aufgerichtet");
        let alpha = dir.path().join("b.png");
        image::RgbaImage::from_fn(10, 10, |x, _| {
            image::Rgba([1, 2, 3, if x == 0 { 0 } else { 255 }])
        })
        .save(&alpha)
        .unwrap();
        assert!(raster_to_jpeg(&alpha, 1, 85, None).unwrap().is_none());
        // Alphakanal ohne Transparenz zählt nicht
        let full = dir.path().join("c.png");
        image::RgbaImage::from_fn(10, 10, |_, _| image::Rgba([1, 2, 3, 255]))
            .save(&full)
            .unwrap();
        assert!(raster_to_jpeg(&full, 1, 85, None).unwrap().is_some());
    }
}
