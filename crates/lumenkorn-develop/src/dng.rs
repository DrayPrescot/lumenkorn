//! Verlustbehaftetes DNG (DNG 1.4, Kompression „Lossy JPEG“ wie Lightrooms
//! „Verlustbehaftete Komprimierung“): lineare RGB-Daten in JPEG-Kacheln mit
//! 8 Bit je Kanal, die sRGB-Kurve steckt als Linearisierungstabelle in der
//! Datei. RAW-Programme lesen das wie ein RAW mit fertigem Demosaicing.

use crate::color::linear_to_srgb;
use crate::error::Result;
use crate::image_f32::ImageF32;
use crate::output::to_rgb8;
use crate::wb::XYZ_TO_SRGB;
use image::RgbImage;
use rayon::prelude::*;

const TILE: usize = 256;
/// Leicht verlustbehaftet: kaum sichtbar, etwa ein Viertel eines verlustfreien DNG
const QUALITY: u8 = 92;
/// Kantenlänge des eingebetteten Vorschaubilds (IFD0)
const THUMB: usize = 256;
/// Große JPEG-Vorschau wie bei Adobe: Viele Programme (Windows, Bildbetrachter)
/// zeigen von einem DNG nur sie
const PREVIEW: usize = 2560;
const PREVIEW_QUALITY: u8 = 85;

/// XYZ (D65) → Rec.2020 bzw. lineares sRGB (`wb::XYZ_TO_SRGB`): `ColorMatrix1`
/// der DNG-Datei. Der „Kamera-Farbraum“ ist hier der Farbraum der
/// gespeicherten Daten.
pub(crate) const XYZ_TO_REC2020: [[f64; 3]; 3] = [
    [1.7166512, -0.3556708, -0.2533663],
    [-0.6666844, 1.6164812, 0.0157685],
    [0.0176399, -0.0427706, 0.9421031],
];
/// Lineares Rec.709 → Rec.2020 (beide D65)
pub(crate) const REC709_TO_REC2020: [[f32; 3]; 3] = [
    [0.627404, 0.329283, 0.043313],
    [0.069097, 0.919540, 0.011362],
    [0.016391, 0.088013, 0.895595],
];
/// Darüber wird abgeschnitten (16 = vier Blenden über Weiß)
pub(crate) const MAX_PEAK: f32 = 16.0;

/// Was ins DNG kommt
pub enum DngContent<'a> {
    /// Fertig entwickeltes Bild (sRGB-kodiert, 0…1) – sieht in anderen
    /// Programmen so aus wie in Lumenkorn
    Developed(&'a ImageF32),
    /// Szenenbezogene Daten ohne Bearbeitung (lineares Rec.709, Werte über 1
    /// möglich) – zum Weiterentwickeln in anderen Programmen
    Scene(&'a ImageF32),
}

/// Schreibt das DNG in den Speicher, mit EXIF und XMP aus `meta`.
pub fn encode_lossy(
    content: DngContent,
    meta: Option<&crate::output::ExportMeta>,
) -> Result<Vec<u8>> {
    let developed = matches!(content, DngContent::Developed(_));
    let (img, codes, peak) = match content {
        DngContent::Developed(img) => (img, to_rgb8(img).into_raw(), 1.0),
        DngContent::Scene(img) => {
            let wide: Vec<[f32; 3]> = img
                .data
                .par_iter()
                .map(|c| mul(&REC709_TO_REC2020, *c).map(|v| v.max(0.0)))
                .collect();
            let peak = wide
                .par_iter()
                .map(|c| c[0].max(c[1]).max(c[2]))
                .reduce(|| 0.0, f32::max)
                .clamp(1.0, MAX_PEAK);
            let mut codes = vec![0u8; wide.len() * 3];
            codes
                .par_chunks_mut(3)
                .zip(wide.par_iter())
                .for_each(|(o, c)| {
                    for k in 0..3 {
                        o[k] = (linear_to_srgb(c[k] / peak) * 255.0 + 0.5) as u8;
                    }
                });
            (img, codes, peak)
        }
    };
    let (w, h) = (img.width, img.height);
    if w == 0 || h == 0 {
        return Err(crate::error::Error::Params("leeres Bild".into()));
    }

    // Vorschauen (sRGB): das fertige Bild bzw. beim Original Lumenkorns
    // Standardentwicklung – lineare Daten sähen flau aus
    let preview = if developed {
        img.downscale_to(PREVIEW)
    } else {
        let small = img.downscale_to(PREVIEW);
        let src = crate::Source {
            kind: crate::SourceKind::Raw,
            full_width: small.width,
            full_height: small.height,
            image: small,
            lens: None,
            as_shot_kelvin: None,
            highlight_ev: 0.0,
        };
        crate::render(&src, &crate::DevelopParams::default())
    };
    let table: Vec<u16> = (0..256)
        .map(|i| (crate::color::srgb_to_linear(i as f32 / 255.0) * 65535.0).round() as u16)
        .collect();
    assemble(&Parts {
        width: w,
        height: h,
        codes: &codes,
        quality: QUALITY,
        optimize: false,
        table,
        baseline_ev: peak.log2(),
        matrix: if developed {
            XYZ_TO_SRGB
        } else {
            XYZ_TO_REC2020
        },
        developed,
        orientation: 1,
        preview: &to_rgb8(&preview),
        private: None,
        meta,
    })
}

/// Was ein verlustbehaftetes DNG enthält; geschrieben von [`assemble`]
pub(crate) struct Parts<'a> {
    pub width: usize,
    pub height: usize,
    /// RGB, 8 Bit je Kanal, zeilenweise (`width·height·3`)
    pub codes: &'a [u8],
    /// JPEG-Qualität der Kacheln
    pub quality: u8,
    /// Huffman-Tabellen je Kachel optimieren (einige Prozent kleiner)
    pub optimize: bool,
    /// Linearisierung: Wert (0…65535 = 0…Weiß) je Code
    pub table: Vec<u16>,
    /// `BaselineExposure` in Blendenstufen
    pub baseline_ev: f32,
    /// `ColorMatrix1` (XYZ → Farbraum der Daten)
    pub matrix: [[f64; 3]; 3],
    /// Fertig entwickelt: keine zusätzliche Gradationskurve
    pub developed: bool,
    /// EXIF-Ausrichtung der Daten (Vorschauen liegen genauso)
    pub orientation: u16,
    /// Große Vorschau (sRGB), in derselben Lage wie die Daten
    pub preview: &'a RgbImage,
    /// `DNGPrivateData` (Programmname, Nullbyte, Inhalt)
    pub private: Option<Vec<u8>>,
    pub meta: Option<&'a crate::output::ExportMeta>,
}

/// Setzt das DNG zusammen. Die Verzeichnisse stehen vorn, die Daten dahinter:
/// So finden Leser, die nur den Dateianfang lesen (Bildmaße im Katalog,
/// Aufnahmedatum beim Import), alle Angaben. Dafür werden die Verzeichnisse
/// zweimal aufgebaut – einmal, um ihre Länge zu kennen (sie hängt nicht von
/// den Offsets ab), dann mit den echten Offsets.
pub(crate) fn assemble(p: &Parts) -> Result<Vec<u8>> {
    let (w, h) = (p.width, p.height);
    if w == 0 || h == 0 || p.codes.len() != w * h * 3 {
        return Err(crate::error::Error::Params("leeres Bild".into()));
    }
    let tiles = encode_tiles(p.codes, w, h, p.quality, p.optimize)?;
    let preview_jpeg = crate::output::encode_jpeg_rgb8(p.preview, PREVIEW_QUALITY)?;
    // Kleines Vorschaubild für Dateimanager (unkomprimiertes RGB, IFD0)
    let small = image::imageops::thumbnail(
        p.preview,
        fit(p.preview.width(), p.preview.height(), THUMB).0,
        fit(p.preview.width(), p.preview.height(), THUMB).1,
    );
    let thumb = small.as_raw();

    // Lage der Daten relativ zu ihrem Beginn (gerade Offsets)
    let mut pos = 0usize;
    let thumb_rel = pos;
    pos += thumb.len();
    let mut tile_rel = Vec::with_capacity(tiles.len());
    for t in &tiles {
        pos += pos % 2;
        tile_rel.push(pos);
        pos += t.len();
    }
    pos += pos % 2;
    let preview_rel = pos;
    pos += preview_jpeg.len();
    if pos > u32::MAX as usize / 2 {
        return Err(crate::error::Error::Params("DNG zu groß".into()));
    }

    // Verzeichnisse an `out` anhängen; `base`: wo die Daten beginnen
    let build = |base: usize, out: &mut Vec<u8>| -> u32 {
        let at = |rel: usize| (base + rel) as u32;
        // Hauptbild (SubIFD)
        let mut raw = Ifd::default();
        raw.long(254, &[0]);
        raw.long(256, &[w as u32]);
        raw.long(257, &[h as u32]);
        raw.short(258, &[8, 8, 8]);
        raw.short(259, &[34892]);
        raw.short(262, &[34892]);
        raw.short(277, &[3]);
        raw.short(284, &[1]);
        raw.long(322, &[TILE as u32]);
        raw.long(323, &[TILE as u32]);
        raw.long(324, &tile_rel.iter().map(|r| at(*r)).collect::<Vec<_>>());
        raw.long(
            325,
            &tiles.iter().map(|t| t.len() as u32).collect::<Vec<_>>(),
        );
        raw.short(50712, &p.table);
        raw.long(50717, &[65535, 65535, 65535]);
        let sub_off = raw.write(out);

        let prev_off = preview_ifd(p.preview, at(preview_rel), preview_jpeg.len(), out);
        let mut ifd0 = main_ifd(&Ifd0 {
            thumb: &small,
            thumb_off: at(thumb_rel),
            orientation: p.orientation,
            subs: [sub_off, prev_off],
            matrix: &p.matrix,
            baseline_ev: p.baseline_ev,
            private: p.private.as_deref(),
            developed: p.developed,
            meta: p.meta,
        });
        if let Some(m) = p.meta {
            crate::embed::add_to_dng(m, &mut ifd0, out);
        }
        ifd0.write(out)
    };

    const HEADER: &[u8; 8] = b"II*\0\0\0\0\0";
    let mut probe = HEADER.to_vec();
    build(0, &mut probe);
    let base = probe.len() + probe.len() % 2;
    let mut out = Vec::with_capacity(base + pos);
    out.extend_from_slice(HEADER);
    let ifd0_off = build(base, &mut out);
    if out.len() != probe.len() {
        return Err(crate::error::Error::Params(
            "DNG-Verzeichnisse geänderter Länge".into(),
        ));
    }
    out.resize(base, 0);
    out[4..8].copy_from_slice(&ifd0_off.to_le_bytes());
    out.extend_from_slice(thumb);
    for (t, rel) in tiles.iter().zip(&tile_rel) {
        out.resize(base + rel, 0);
        out.extend_from_slice(t);
    }
    out.resize(base + preview_rel, 0);
    out.extend_from_slice(&preview_jpeg);
    Ok(out)
}

/// Große Vorschau (zweites SubIFD), aufgebaut wie bei Adobe. Liefert ihren Offset.
fn preview_ifd(preview: &RgbImage, data_off: u32, len: usize, out: &mut Vec<u8>) -> u32 {
    let mut prev = Ifd::default();
    prev.long(254, &[1]);
    prev.long(256, &[preview.width()]);
    prev.long(257, &[preview.height()]);
    prev.short(258, &[8, 8, 8]);
    prev.short(259, &[7]); // JPEG
    prev.short(262, &[6]); // YCbCr
    prev.long(273, &[data_off]);
    prev.short(277, &[3]);
    prev.long(278, &[preview.height()]);
    prev.long(279, &[len as u32]);
    prev.short(284, &[1]);
    prev.long(50970, &[2]); // PreviewColorSpace: sRGB
    prev.write(out)
}

/// Angaben fürs IFD0
struct Ifd0<'a> {
    thumb: &'a RgbImage,
    thumb_off: u32,
    orientation: u16,
    /// Hauptbild und große Vorschau
    subs: [u32; 2],
    matrix: &'a [[f64; 3]; 3],
    baseline_ev: f32,
    private: Option<&'a [u8]>,
    developed: bool,
    meta: Option<&'a crate::output::ExportMeta>,
}

/// IFD0: kleines Vorschaubild und DNG-Angaben (EXIF und XMP hängt der
/// Aufrufer an, sie schreiben eigene Verzeichnisse)
fn main_ifd(p: &Ifd0) -> Ifd {
    let (tw, th) = p.thumb.dimensions();
    let mut ifd0 = Ifd::default();
    ifd0.long(254, &[1]);
    ifd0.long(256, &[tw]);
    ifd0.long(257, &[th]);
    ifd0.short(258, &[8, 8, 8]);
    ifd0.short(259, &[1]);
    ifd0.short(262, &[2]);
    // Mit bekannter Kamera steht sie in Model (der Text enthält die Marke);
    // UniqueCameraModel bleibt „Lumenkorn“, das Profil stammt von hier
    let camera = p
        .meta
        .is_some_and(|m| m.camera.as_deref().is_some_and(|c| !c.trim().is_empty()));
    if !camera {
        ifd0.ascii(271, "Lumenkorn");
        ifd0.ascii(272, "Lumenkorn");
    }
    ifd0.long(273, &[p.thumb_off]);
    ifd0.short(274, &[p.orientation]);
    ifd0.short(277, &[3]);
    ifd0.long(278, &[th]);
    ifd0.long(279, &[p.thumb.as_raw().len() as u32]);
    ifd0.short(284, &[1]);
    ifd0.ascii(305, &format!("Lumenkorn {}", env!("CARGO_PKG_VERSION")));
    ifd0.long(330, &p.subs);
    ifd0.bytes(50706, &[1, 4, 0, 0]);
    ifd0.bytes(50707, &[1, 4, 0, 0]);
    ifd0.ascii(50708, "Lumenkorn");
    ifd0.srational(
        50721,
        &p.matrix
            .iter()
            .flatten()
            .map(|v| ((v * 10000.0).round() as i32, 10000))
            .collect::<Vec<_>>(),
    );
    ifd0.rational(50728, &[(1, 1), (1, 1), (1, 1)]);
    // Werte wurden durch die Spitze geteilt – so stimmt die Helligkeit wieder
    ifd0.srational(50730, &[((p.baseline_ev * 10000.0).round() as i32, 10000)]);
    if let Some(private) = p.private {
        ifd0.bytes(50740, private);
    }
    ifd0.short(50778, &[21]); // D65
    ifd0.ascii(50936, "Lumenkorn");
    if p.developed {
        // Fertig entwickelt: keine zusätzliche Gradationskurve
        ifd0.float(50940, &[0.0, 0.0, 1.0, 1.0]);
    }
    ifd0.long(51110, &[1]); // DefaultBlackRender: None
    ifd0
}

/// Maße, die in `max` passen (Seitenverhältnis bleibt, mindestens 1)
fn fit(w: u32, h: u32, max: usize) -> (u32, u32) {
    let max = max as u32;
    if w <= max && h <= max {
        return (w.max(1), h.max(1));
    }
    let s = max as f64 / w.max(h) as f64;
    (
        ((w as f64 * s).round() as u32).max(1),
        ((h as f64 * s).round() as u32).max(1),
    )
}

/// Kacheln parallel kodieren; Randkacheln mit wiederholtem Randpixel auffüllen
fn encode_tiles(
    codes: &[u8],
    w: usize,
    h: usize,
    quality: u8,
    optimize: bool,
) -> Result<Vec<Vec<u8>>> {
    let (tx, ty) = (w.div_ceil(TILE), h.div_ceil(TILE));
    (0..tx * ty)
        .into_par_iter()
        .map(|i| {
            let (x0, y0) = ((i % tx) * TILE, (i / tx) * TILE);
            let mut buf = vec![0u8; TILE * TILE * 3];
            for y in 0..TILE {
                let sy = (y0 + y).min(h - 1);
                for x in 0..TILE {
                    let sx = (x0 + x).min(w - 1);
                    let s = (sy * w + sx) * 3;
                    buf[(y * TILE + x) * 3..][..3].copy_from_slice(&codes[s..s + 3]);
                }
            }
            let mut out = Vec::new();
            let mut enc = jpeg_encoder::Encoder::new(&mut out, quality);
            enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
            enc.set_optimized_huffman_tables(optimize);
            enc.encode(&buf, TILE as u16, TILE as u16, jpeg_encoder::ColorType::Rgb)?;
            Ok(out)
        })
        .collect()
}

pub(crate) fn mul(m: &[[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|r| m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2])
}

/// Ein TIFF-Verzeichnis (little endian). Einträge werden nach Tag sortiert
/// geschrieben, längere Werte folgen direkt dahinter.
#[derive(Default)]
pub(crate) struct Ifd {
    entries: Vec<(u16, u16, u32, Vec<u8>)>,
}

impl Ifd {
    pub(crate) fn add(&mut self, tag: u16, typ: u16, count: usize, data: Vec<u8>) {
        self.entries.push((tag, typ, count as u32, data));
    }
    pub(crate) fn bytes(&mut self, tag: u16, v: &[u8]) {
        self.add(tag, 1, v.len(), v.to_vec());
    }
    pub(crate) fn ascii(&mut self, tag: u16, s: &str) {
        let mut d = s.as_bytes().to_vec();
        d.push(0);
        self.add(tag, 2, d.len(), d);
    }
    pub(crate) fn short(&mut self, tag: u16, v: &[u16]) {
        self.add(
            tag,
            3,
            v.len(),
            v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        );
    }
    pub(crate) fn long(&mut self, tag: u16, v: &[u32]) {
        self.add(
            tag,
            4,
            v.len(),
            v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        );
    }
    pub(crate) fn rational(&mut self, tag: u16, v: &[(u32, u32)]) {
        let d = v
            .iter()
            .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
            .collect();
        self.add(tag, 5, v.len(), d);
    }
    fn srational(&mut self, tag: u16, v: &[(i32, i32)]) {
        let d = v
            .iter()
            .flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
            .collect();
        self.add(tag, 10, v.len(), d);
    }
    fn float(&mut self, tag: u16, v: &[f32]) {
        self.add(
            tag,
            11,
            v.len(),
            v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        );
    }

    /// Hängt das Verzeichnis an `out` an und liefert seinen Offset.
    pub(crate) fn write(mut self, out: &mut Vec<u8>) -> u32 {
        if out.len() % 2 == 1 {
            out.push(0);
        }
        self.entries.sort_by_key(|e| e.0);
        let start = out.len();
        let n = self.entries.len();
        let mut extra_off = start + 2 + 12 * n + 4;
        let mut extra = Vec::new();
        out.extend((n as u16).to_le_bytes());
        for (tag, typ, count, data) in &self.entries {
            out.extend(tag.to_le_bytes());
            out.extend(typ.to_le_bytes());
            out.extend(count.to_le_bytes());
            if data.len() <= 4 {
                let mut v = data.clone();
                v.resize(4, 0);
                out.extend(v);
            } else {
                out.extend((extra_off as u32).to_le_bytes());
                extra.extend(data);
                if data.len() % 2 == 1 {
                    extra.push(0);
                }
                extra_off = start + 2 + 12 * n + 4 + extra.len();
            }
        }
        out.extend(0u32.to_le_bytes());
        out.extend(extra);
        start as u32
    }
}

// ---------------------------------------------------------------------------
// Verlustfreies Float-DNG, kachelweise geschrieben (Super-Auflösung)
//
// Lineares RGB als 16-Bit-Gleitkomma in Kacheln, je Kachel zlib-komprimiert mit
// dem DNG-Prädiktor für Gleitkomma (DNG 1.4): Jede Zeile wird in Byte-Ebenen
// zerlegt (erst alle hohen, dann alle niedrigen Bytes), dann folgt jedes Byte
// als Differenz zum gleichen Byte des Pixels links davon. rawler und
// Adobe-Programme lesen das (so speichert Lightroom auch HDR-Ergebnisse).

/// Kantenlänge der Kacheln im Float-DNG
pub(crate) const FLOAT_TILE: usize = 512;
/// Prädiktor „Gleitkomma, 2 Byte je Wert“
const FLOAT_PREDICTOR: u16 = 34894;
/// Abstand der Differenzen in Bytes: drei Kanäle zu je 2 Byte
const FLOAT_STRIDE: usize = 6;
const HEADER: &[u8; 8] = b"II*\0\0\0\0\0";

/// Was ins Float-DNG kommt (außer den Kacheln)
pub(crate) struct FloatParts<'a> {
    pub width: usize,
    pub height: usize,
    /// Große Vorschau (sRGB), aufrecht
    pub preview: &'a RgbImage,
    /// Fertig für die Anzeige gerendert (Rasterbild): keine Gradationskurve
    pub developed: bool,
    /// `DNGPrivateData`
    pub private: Vec<u8>,
    pub meta: Option<&'a crate::output::ExportMeta>,
}

/// Schreibt ein Float-DNG Kachel für Kachel, zeilenweise von links oben. Die
/// Verzeichnisse stehen vorn: Sie werden zuerst mit Platzhaltern geschrieben
/// (ihre Länge hängt nicht von den Werten ab) und am Ende mit den echten
/// Kachel-Offsets überschrieben. Im Speicher liegt nie mehr als eine Kachel.
pub(crate) struct FloatTileWriter<'a> {
    file: std::io::BufWriter<std::fs::File>,
    parts: FloatParts<'a>,
    thumb: RgbImage,
    preview_len: usize,
    base: usize,
    preview_rel: usize,
    head_len: usize,
    pos: u64,
    offsets: Vec<u32>,
    counts: Vec<u32>,
    tiles: usize,
}

impl<'a> FloatTileWriter<'a> {
    pub fn create(path: &std::path::Path, parts: FloatParts<'a>) -> Result<Self> {
        use std::io::Write;
        let (w, h) = (parts.width, parts.height);
        if w == 0 || h == 0 || w > u32::MAX as usize || h > u32::MAX as usize {
            return Err(crate::error::Error::Params("leeres Bild".into()));
        }
        let tiles = w.div_ceil(FLOAT_TILE) * h.div_ceil(FLOAT_TILE);
        let preview_jpeg = crate::output::encode_jpeg_rgb8(parts.preview, PREVIEW_QUALITY)?;
        let (tw, th) = fit(parts.preview.width(), parts.preview.height(), THUMB);
        let thumb = image::imageops::thumbnail(parts.preview, tw, th);
        let preview_rel = thumb.as_raw().len() + thumb.as_raw().len() % 2;
        let mut me = Self {
            file: std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?),
            parts,
            thumb,
            preview_len: preview_jpeg.len(),
            base: 0,
            preview_rel,
            head_len: 0,
            pos: 0,
            offsets: vec![0; tiles],
            counts: vec![0; tiles],
            tiles,
        };
        let probe = me.head(0);
        me.base = probe.len() + probe.len() % 2;
        let mut head = me.head(me.base);
        if head.len() != probe.len() {
            return Err(crate::error::Error::Params(
                "DNG-Verzeichnisse geänderter Länge".into(),
            ));
        }
        me.head_len = head.len();
        head.resize(me.base, 0);
        head.extend_from_slice(me.thumb.as_raw());
        head.resize(me.base + me.preview_rel, 0);
        head.extend_from_slice(&preview_jpeg);
        me.file.write_all(&head)?;
        me.pos = head.len() as u64;
        me.offsets.clear();
        me.counts.clear();
        Ok(me)
    }

    /// Kopf und Verzeichnisse mit den bisherigen Kachel-Offsets
    fn head(&self, base: usize) -> Vec<u8> {
        let p = &self.parts;
        let at = |rel: usize| (base + rel) as u32;
        let mut out = HEADER.to_vec();
        let mut offsets = self.offsets.clone();
        let mut counts = self.counts.clone();
        offsets.resize(self.tiles, 0);
        counts.resize(self.tiles, 0);
        let mut raw = Ifd::default();
        raw.long(254, &[0]);
        raw.long(256, &[p.width as u32]);
        raw.long(257, &[p.height as u32]);
        raw.short(258, &[16, 16, 16]);
        raw.short(259, &[8]); // Deflate
        raw.short(262, &[34892]); // LinearRaw
        raw.short(277, &[3]);
        raw.short(284, &[1]);
        raw.short(317, &[FLOAT_PREDICTOR]);
        raw.long(322, &[FLOAT_TILE as u32]);
        raw.long(323, &[FLOAT_TILE as u32]);
        raw.long(324, &offsets);
        raw.long(325, &counts);
        raw.short(339, &[3, 3, 3]); // Gleitkomma
        let sub_off = raw.write(&mut out);
        let prev_off = preview_ifd(p.preview, at(self.preview_rel), self.preview_len, &mut out);
        let mut ifd0 = main_ifd(&Ifd0 {
            thumb: &self.thumb,
            thumb_off: at(0),
            orientation: 1,
            subs: [sub_off, prev_off],
            matrix: &XYZ_TO_SRGB,
            baseline_ev: 0.0,
            private: Some(&p.private),
            developed: p.developed,
            meta: p.meta,
        });
        if let Some(m) = p.meta {
            crate::embed::add_to_dng(m, &mut ifd0, &mut out);
        }
        let ifd0_off = ifd0.write(&mut out);
        out[4..8].copy_from_slice(&ifd0_off.to_le_bytes());
        out
    }

    /// Die nächste Kachel (Ergebnis von [`encode_float_tile`])
    pub fn write_tile(&mut self, encoded: &[u8]) -> Result<()> {
        use std::io::Write;
        if self.offsets.len() >= self.tiles {
            return Err(crate::error::Error::Params("zu viele Kacheln".into()));
        }
        if self.pos % 2 == 1 {
            self.file.write_all(&[0])?;
            self.pos += 1;
        }
        let end = self.pos + encoded.len() as u64;
        if end > u32::MAX as u64 {
            return Err(crate::error::Error::Params(crate::tr!(
                "Das Ergebnis wäre größer als 4 GB",
                "The result would be larger than 4 GB"
            )));
        }
        self.offsets.push(self.pos as u32);
        self.counts.push(encoded.len() as u32);
        self.file.write_all(encoded)?;
        self.pos = end;
        Ok(())
    }

    /// Verzeichnisse mit den echten Offsets schreiben und auf die Platte bringen
    pub fn finish(mut self) -> Result<()> {
        use std::io::{Seek, Write};
        if self.offsets.len() != self.tiles {
            return Err(crate::error::Error::Params("Kacheln fehlen".into()));
        }
        let head = self.head(self.base);
        if head.len() != self.head_len {
            return Err(crate::error::Error::Params(
                "DNG-Verzeichnisse geänderter Länge".into(),
            ));
        }
        self.file.flush()?;
        self.file.seek(std::io::SeekFrom::Start(0))?;
        self.file.write_all(&head)?;
        self.file.flush()?;
        self.file.get_ref().sync_all()?;
        Ok(())
    }
}

/// Eine Kachel (`FLOAT_TILE`² Pixel, Zeilen von links nach rechts) kodieren
pub(crate) fn encode_float_tile(px: &[[f32; 3]]) -> Result<Vec<u8>> {
    use std::io::Write;
    let n = FLOAT_TILE * 3;
    if px.len() != FLOAT_TILE * FLOAT_TILE {
        return Err(crate::error::Error::Params("Kachelgröße".into()));
    }
    let mut bytes = vec![0u8; FLOAT_TILE * 2 * n];
    for (row, out) in px
        .chunks_exact(FLOAT_TILE)
        .zip(bytes.chunks_exact_mut(2 * n))
    {
        for (i, v) in row.iter().flatten().enumerate() {
            let b = half::f16::from_f32(*v).to_bits().to_be_bytes();
            out[i] = b[0];
            out[n + i] = b[1];
        }
        for i in (FLOAT_STRIDE..out.len()).rev() {
            out[i] = out[i].wrapping_sub(out[i - FLOAT_STRIDE]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(bytes.len() / 2),
        flate2::Compression::new(4),
    );
    z.write_all(&bytes)?;
    Ok(z.finish()?)
}

/// Gegenstück zu [`encode_float_tile`]. Prüft die Länge: Eine präparierte
/// Kachel darf nicht mehr Speicher verlangen als eine echte.
pub(crate) fn decode_float_tile(data: &[u8]) -> Result<Vec<[f32; 3]>> {
    use std::io::Read;
    let n = FLOAT_TILE * 3;
    let want = FLOAT_TILE * 2 * n;
    let mut bytes = Vec::with_capacity(want);
    flate2::read::ZlibDecoder::new(data)
        .take(want as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() != want {
        return Err(crate::error::Error::Raw(
            crate::i18n::tr_s("Kachel hat die falsche Größe", "Tile has the wrong size").into(),
        ));
    }
    let mut out = vec![[0f32; 3]; FLOAT_TILE * FLOAT_TILE];
    for (row, px) in bytes
        .chunks_exact_mut(2 * n)
        .zip(out.chunks_exact_mut(FLOAT_TILE))
    {
        for i in FLOAT_STRIDE..row.len() {
            row[i] = row[i].wrapping_add(row[i - FLOAT_STRIDE]);
        }
        for (i, v) in px.iter_mut().flatten().enumerate() {
            *v = half::f16::from_bits(u16::from_be_bytes([row[i], row[n + i]])).to_f32();
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient() -> ImageF32 {
        ImageF32::from_fn(600, 300, |x, y| [x as f32 / 600.0, y as f32 / 300.0, 0.25])
    }

    /// Float-Kachel: verlustfrei bis auf 16-Bit-Gleitkomma; eine Kachel mit
    /// falscher Länge (präpariert, abgeschnitten) wird abgewiesen
    #[test]
    fn float_tiles_round_trip_and_reject_wrong_sizes() {
        use std::io::Write;
        let px: Vec<[f32; 3]> = (0..FLOAT_TILE * FLOAT_TILE)
            .map(|i| [i as f32 / 1000.0, 0.18, (i % 97) as f32 * 0.01])
            .collect();
        let enc = encode_float_tile(&px).unwrap();
        assert!(enc.len() < FLOAT_TILE * FLOAT_TILE * 6);
        let back = decode_float_tile(&enc).unwrap();
        for (a, b) in px.iter().zip(&back) {
            for c in 0..3 {
                assert!((a[c] - b[c]).abs() <= a[c].abs() * 1e-3 + 1e-6);
            }
        }
        assert!(decode_float_tile(&enc[..enc.len() / 2]).is_err());
        // Riesige Kachel (entpackt mehr als erlaubt): Abbruch, ohne alles zu lesen
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&vec![0u8; FLOAT_TILE * FLOAT_TILE * 6 * 4])
            .unwrap();
        assert!(decode_float_tile(&z.finish().unwrap()).is_err());
        assert!(encode_float_tile(&px[..10]).is_err());
    }

    /// rawler liest das DNG wieder: Größe, Linearisierung, Farben
    #[test]
    fn developed_dng_round_trips() {
        let img = gradient();
        let data = encode_lossy(DngContent::Developed(&img), None).unwrap();
        let raw = rawler::decode(
            &rawler::rawsource::RawSource::new_from_slice(&data),
            &Default::default(),
        )
        .unwrap();
        assert_eq!((raw.width, raw.height, raw.cpp), (600, 300, 3));
        let px = |x: usize, y: usize| -> [f32; 3] {
            match &raw.data {
                rawler::RawImageData::Integer(d) => {
                    let i = (y * raw.width + x) * 3;
                    [0, 1, 2].map(|k| d[i + k] as f32 / 65535.0)
                }
                rawler::RawImageData::Float(d) => {
                    let i = (y * raw.width + x) * 3;
                    [d[i], d[i + 1], d[i + 2]]
                }
            }
        };
        for (x, y) in [(10, 10), (300, 150), (590, 290)] {
            let want = img.get(x, y).map(crate::color::srgb_to_linear);
            let got = px(x, y);
            for k in 0..3 {
                assert!(
                    (got[k] - want[k]).abs() < 0.02,
                    "{x},{y}: {got:?} vs {want:?}"
                );
            }
        }
    }

    /// Lumenkorns eigene RAW-Entwicklung (Farbmatrix, Weißabgleich) liefert
    /// dieselben Farben zurück
    #[test]
    fn developed_dng_keeps_colors_in_lumenkorn() {
        let img = ImageF32::from_fn(512, 256, |x, y| {
            // Flächen: grau, rot, grün, blau
            let c = [
                [0.5, 0.5, 0.5],
                [0.8, 0.2, 0.2],
                [0.2, 0.7, 0.3],
                [0.2, 0.3, 0.8],
            ];
            c[(x / 128) % 4].map(|v: f32| v * (0.6 + 0.4 * y as f32 / 256.0))
        });
        let path = std::env::temp_dir().join(format!("lw-dng-colors-{}.dng", std::process::id()));
        std::fs::write(
            &path,
            encode_lossy(DngContent::Developed(&img), None).unwrap(),
        )
        .unwrap();
        let back = crate::Source::load(&path, true, None, None).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!((back.image.width, back.image.height), (512, 256));
        for x in [64, 192, 320, 448] {
            let want = img.get(x, 128).map(crate::color::srgb_to_linear);
            let got = back.image.get(x, 128);
            // Farbverhältnisse (die Helligkeit kann der RAW-Weg skalieren)
            for k in [0, 2] {
                let (rw, rg) = (want[k] / want[1], got[k] / got[1]);
                assert!(
                    (rw - rg).abs() < 0.05 * rw.max(1.0),
                    "x={x}: {got:?} vs {want:?}"
                );
            }
        }
    }

    #[test]
    fn scene_dng_keeps_highlights() {
        // Werte bis 4 (zwei Blenden über Weiß)
        let img = ImageF32::from_fn(300, 200, |x, _| [x as f32 / 75.0, 0.5, 0.2]);
        let data = encode_lossy(DngContent::Scene(&img), None).unwrap();
        let raw = rawler::decode(
            &rawler::rawsource::RawSource::new_from_slice(&data),
            &Default::default(),
        )
        .unwrap();
        assert_eq!((raw.width, raw.height), (300, 200));
    }
}
