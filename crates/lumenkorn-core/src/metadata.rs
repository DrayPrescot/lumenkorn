//! Metadaten: EXIF lesen und einen schnellen Inhalts-Hash bilden.

use crate::exif_guard;
use crate::formats::ImageKind;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// EXIF-Orientierung 1–8.
    pub orientation: Option<i64>,
    /// ISO-8601 ohne Zeitzone, z. B. `2024-06-01T14:03:22`.
    pub captured_at: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub iso: Option<i64>,
    pub exposure: Option<String>,
    pub aperture: Option<f64>,
    pub focal_length: Option<f64>,
    /// Aufnahmeort aus den GPS-Daten (Breite, Länge in Grad, WGS 84)
    pub gps: Option<(f64, f64)>,
}

const HASH_CHUNK: u64 = 64 * 1024;

/// Hash über Dateigröße sowie Anfang und Ende der Datei.
///
/// Liest höchstens 128 KiB und erkennt damit verschobene oder umbenannte
/// Dateien zuverlässig genug, ohne große RAWs komplett lesen zu müssen.
pub(crate) fn quick_hash(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&len.to_le_bytes());

    let mut buf = vec![0u8; HASH_CHUNK as usize];
    let n = read_up_to(&mut f, &mut buf)?;
    hasher.update(&buf[..n]);

    if len > HASH_CHUNK * 2 {
        f.seek(SeekFrom::End(-(HASH_CHUNK as i64)))?;
        let n = read_up_to(&mut f, &mut buf)?;
        hasher.update(&buf[..n]);
    } else if len > HASH_CHUNK {
        let n = read_up_to(&mut f, &mut buf)?;
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex()[..32].to_string())
}

fn read_up_to(f: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match f.read(&mut buf[total..])? {
            0 => break,
            n => total += n,
        }
    }
    Ok(total)
}

/// Liest EXIF und Abmessungen. Fehler führen zu leeren Feldern, nie zum Abbruch.
pub fn read(path: &Path, kind: ImageKind) -> Metadata {
    let (exif, raw_dims) = read_exif_and_dims(path, kind == ImageKind::Raw);
    let mut m = exif.unwrap_or_default();

    if lumenkorn_develop::exr_io::is_exr(path) {
        if let Some((w, h)) = lumenkorn_develop::exr_io::dimensions(path) {
            m.width = Some(w as i64);
            m.height = Some(h as i64);
        }
        return m;
    }
    // Für Rasterbilder sind die echten Pixelmaße billig und verlässlicher als EXIF.
    if kind == ImageKind::Raster
        && let Ok((w, h)) = lumenkorn_develop::raster::dimensions(path)
    {
        m.width = Some(w as i64);
        m.height = Some(h as i64);
    }

    // Bei manchen RAWs (NEF, ARW …) beschreibt IFD0 nur das Mini-Thumbnail
    // (z. B. 160×120) – dann stimmten Seitenverhältnis im Raster und
    // Größenangabe nicht. Die Sensormaße stehen in den Unter-IFDs.
    if kind == ImageKind::Raw
        && m.width.max(m.height).unwrap_or(0) < 1000
        && let Some((w, h)) = raw_dims.or_else(|| tiff_raw_dims(path))
    {
        m.width = Some(w as i64);
        m.height = Some(h as i64);
    }

    // Bei 90°-Drehung Breite und Höhe tauschen, damit das Raster korrekt layoutet.
    if matches!(m.orientation, Some(5..=8)) {
        std::mem::swap(&mut m.width, &mut m.height);
    }
    m
}

/// Größtes Vollbild (NewSubfileType 0) in den IFDs und SubIFDs eines
/// TIFF-basierten RAWs. Liest nur den Dateianfang.
pub(crate) fn tiff_raw_dims(path: &Path) -> Option<(u32, u32)> {
    let mut buf = Vec::new();
    File::open(path)
        .ok()?
        .take(1 << 20)
        .read_to_end(&mut buf)
        .ok()?;
    tiff_raw_dims_in(&buf)
}

fn tiff_raw_dims_in(d: &[u8]) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u32)> = None;
    for f in lumenkorn_develop::tiff_dims::frames(d) {
        if f.subfile == 0 && f.width.max(f.height) > best.map_or(0, |(a, b)| a.max(b)) {
            best = Some((f.width, f.height));
        }
    }
    // Kleiner sind nur EXIF-Thumbnails (160 × 120), nie das Sensorbild
    best.filter(|(w, h)| *w >= 160 && *h >= 160)
}

/// Aufnahmezeit, EXIF-Ausrichtung und Kamera – nutzt denselben Kopf-zuerst-Leser
/// wie [`read`] (für TIFF/RAW erst 1 MiB, nur bei ausgelagertem IFD den Rest).
pub fn read_capture(path: &Path) -> (Option<String>, Option<i64>, Option<String>) {
    read_exif(path).map_or((None, None, None), |m| {
        (m.captured_at, m.orientation, m.camera)
    })
}

fn read_exif(path: &Path) -> Option<Metadata> {
    read_exif_and_dims(path, false).0
}

fn read_exif_and_dims(path: &Path, want_raw_dims: bool) -> (Option<Metadata>, Option<(u32, u32)>) {
    let Ok(file) = File::open(path) else {
        return (None, None);
    };
    exif_from_with_dims(&mut BufReader::new(file), want_raw_dims)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TiffKind {
    Standard,
    Rw2,
    OrfLe,
    OrfBe,
}

#[cfg(test)]
fn exif_from<R: BufRead + Seek>(reader: &mut R) -> Option<Metadata> {
    exif_from_with_dims(reader, false).0
}

fn exif_from_with_dims<R: BufRead + Seek>(
    reader: &mut R,
    want_raw_dims: bool,
) -> (Option<Metadata>, Option<(u32, u32)>) {
    let Ok(head) = reader.fill_buf() else {
        return (None, None);
    };
    // Panasonic RW2 („IIU“) und Olympus ORF („IIRO“, „IIRS“, „MMOR“) sind TIFF
    // mit eigener Kennung, die `kamadak-exif` nicht erkennt – ohne Sonderweg
    // fehlten Ausrichtung, Datum und Kamera.
    let kind = match head.get(0..4) {
        Some(b"II*\0") | Some(b"MM\0*") => Some(TiffKind::Standard),
        Some([b'I', b'I', 0x55, 0]) => Some(TiffKind::Rw2),
        Some(b"IIRO") | Some(b"IIRS") => Some(TiffKind::OrfLe),
        Some(b"MMOR") => Some(TiffKind::OrfBe),
        _ => None,
    };
    let Some(kind) = kind else {
        let exif = exif_guard::read_container(reader);
        return (exif.as_ref().map(exif_fields), None);
    };

    // TIFF/RAW zuerst nur bis 1 MiB lesen: IFD0, ExifIFD und GPSIFD liegen bei
    // fast allen Kameras am Anfang; den Rest der Datei (20–100 MB) nur laden,
    // wenn ein relevantes IFD oder ein Feldwert tatsächlich dahinter liegt.
    let mut buf = Vec::new();
    if reader
        .by_ref()
        .take(exif_guard::TIFF_HEAD_BYTES as u64)
        .read_to_end(&mut buf)
        .is_err()
        || buf.len() < 8
    {
        return (None, None);
    }
    match kind {
        TiffKind::Rw2 | TiffKind::OrfLe => buf[2..4].copy_from_slice(&[42, 0]),
        TiffKind::OrfBe => buf[2..4].copy_from_slice(&[0, 42]),
        TiffKind::Standard => {}
    }
    let raw_dims = want_raw_dims.then(|| tiff_raw_dims_in(&buf)).flatten();
    let mut complete_file = buf.len() < exif_guard::TIFF_HEAD_BYTES;
    if !complete_file && exif_guard::tiff_needs_more(&buf) {
        if !exif_guard::read_rest_limited(reader, &mut buf) {
            return (None, raw_dims);
        }
        complete_file = true;
    }

    if kind == TiffKind::Standard {
        let meta = exif_guard::read_tiff(buf).map(|e| exif_fields(&e));
        return (meta, raw_dims);
    }

    // RW2 legt Datum/Belichtung/GPS teils nur ins eingebettete JPEG (Tag 0x002E),
    // das über 1 MiB hinausreichen kann: fehlt Datum oder Belichtung noch, den
    // Rest nachladen und erneut auswerten.
    if kind == TiffKind::Rw2 && !complete_file {
        let meta = exif_from_tiff(buf.clone());
        let incomplete = meta
            .as_ref()
            .is_none_or(|m| m.captured_at.is_none() || m.exposure.is_none());
        if incomplete && exif_guard::read_rest_limited(reader, &mut buf) {
            return (exif_from_tiff(buf), raw_dims);
        }
        return (meta, raw_dims);
    }
    (exif_from_tiff(buf), raw_dims)
}

/// TIFF-RAW mit korrigierter Kennung. RW2 legt Datum und Belichtung oft nur
/// in das eingebettete JPEG (Tag 0x002E) – daraus wird Fehlendes ergänzt.
fn exif_from_tiff(buf: Vec<u8>) -> Option<Metadata> {
    use exif::{Context, In, Tag, Value};
    let exif = exif_guard::read_tiff(buf)?;
    let mut m = exif_fields(&exif);
    // RW2: Bildbereich steht in eigenen Tags (Ränder oben, links, unten, rechts)
    let border = |t: u16| {
        exif.get_field(Tag(Context::Tiff, t), In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
            .map(i64::from)
    };
    if m.width.is_none()
        && let (Some(top), Some(left), Some(bottom), Some(right)) =
            (border(4), border(5), border(6), border(7))
        && right > left
        && bottom > top
    {
        m.width = Some(right - left);
        m.height = Some(bottom - top);
    }
    let jpeg = match exif.get_field(Tag(Context::Tiff, 0x002E), In::PRIMARY) {
        Some(f) => match &f.value {
            Value::Undefined(b, _) | Value::Byte(b) => Some(b.clone()),
            _ => None,
        },
        None => None,
    };
    if let Some(inner) = jpeg.and_then(|j| exif_guard::read_container(&mut std::io::Cursor::new(j)))
    {
        let j = exif_fields(&inner);
        m.orientation = m.orientation.or(j.orientation);
        m.captured_at = m.captured_at.or(j.captured_at);
        m.camera = m.camera.or(j.camera);
        m.lens = m.lens.or(j.lens);
        m.iso = m.iso.or(j.iso);
        m.exposure = m.exposure.or(j.exposure);
        m.aperture = m.aperture.or(j.aperture);
        m.focal_length = m.focal_length.or(j.focal_length);
        m.gps = m.gps.or(j.gps);
    }
    Some(m)
}

fn exif_fields(exif: &exif::Exif) -> Metadata {
    use exif::{In, Tag, Value};

    let text = |tag: Tag| -> Option<String> {
        let f = exif.get_field(tag, In::PRIMARY)?;
        let s = match &f.value {
            Value::Ascii(v) => v
                .iter()
                .map(|b| {
                    String::from_utf8_lossy(b)
                        .trim_matches(char::from(0))
                        .trim()
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join(" "),
            _ => f.display_value().to_string(),
        };
        let s = s.trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    let uint = |tag: Tag| -> Option<i64> {
        exif.get_field(tag, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
            .map(i64::from)
    };
    let rational = |tag: Tag| -> Option<f64> {
        match &exif.get_field(tag, In::PRIMARY)?.value {
            Value::Rational(v) if !v.is_empty() && v[0].denom != 0 => Some(v[0].to_f64()),
            _ => None,
        }
    };

    let make = text(Tag::Make);
    let model = text(Tag::Model);
    let camera = match (make, model) {
        // Viele Hersteller wiederholen die Marke im Modellnamen („Canon Canon EOS R5“).
        (Some(mk), Some(md)) if md.to_lowercase().starts_with(&mk.to_lowercase()) => Some(md),
        (Some(mk), Some(md)) => Some(format!("{mk} {md}")),
        (a, b) => a.or(b),
    };

    let captured_at = text(Tag::DateTimeOriginal)
        .or_else(|| text(Tag::DateTime))
        .and_then(|s| exif_date_to_iso(&s));

    let exposure = match &exif
        .get_field(Tag::ExposureTime, In::PRIMARY)
        .map(|f| &f.value)
    {
        Some(Value::Rational(v)) if !v.is_empty() && v[0].denom != 0 => {
            let r = v[0];
            let secs = r.to_f64();
            Some(if secs < 1.0 && secs > 0.0 {
                format!("1/{}", (1.0 / secs).round() as i64)
            } else {
                format!("{secs}s")
            })
        }
        _ => None,
    };

    Metadata {
        width: uint(Tag::PixelXDimension).or_else(|| uint(Tag::ImageWidth)),
        height: uint(Tag::PixelYDimension).or_else(|| uint(Tag::ImageLength)),
        orientation: uint(Tag::Orientation).filter(|o| (1..=8).contains(o)),
        captured_at,
        camera,
        lens: text(Tag::LensModel),
        iso: uint(Tag::PhotographicSensitivity),
        exposure,
        aperture: rational(Tag::FNumber),
        focal_length: rational(Tag::FocalLength),
        gps: gps(exif),
    }
}

/// GPS-Position aus EXIF: Grad, Minuten, Sekunden und Himmelsrichtung.
/// Nullpunkt (0, 0) und unmögliche Werte gelten als „kein Ort“ – manche
/// Kameras schreiben ohne Empfang Nullen.
fn gps(exif: &exif::Exif) -> Option<(f64, f64)> {
    use exif::{In, Tag, Value};
    let dms = |tag: Tag| -> Option<f64> {
        match &exif.get_field(tag, In::PRIMARY)?.value {
            Value::Rational(v) if v.len() >= 3 && v.iter().all(|r| r.denom != 0) => {
                Some(v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0)
            }
            Value::Rational(v) if !v.is_empty() && v[0].denom != 0 => Some(v[0].to_f64()),
            _ => None,
        }
    };
    let reference = |tag: Tag| -> Option<u8> {
        match &exif.get_field(tag, In::PRIMARY)?.value {
            Value::Ascii(v) => v.first()?.first().map(u8::to_ascii_uppercase),
            _ => None,
        }
    };
    let mut lat = dms(Tag::GPSLatitude)?;
    let mut lon = dms(Tag::GPSLongitude)?;
    if reference(Tag::GPSLatitudeRef) == Some(b'S') {
        lat = -lat;
    }
    if reference(Tag::GPSLongitudeRef) == Some(b'W') {
        lon = -lon;
    }
    let valid = lat.is_finite()
        && lon.is_finite()
        && lat.abs() <= 90.0
        && lon.abs() <= 180.0
        && (lat.abs() > 1e-6 || lon.abs() > 1e-6);
    valid.then_some((lat, lon))
}

/// Nur den Aufnahmeort lesen (Nachtragen für Fotos, die vor dem Lesen von
/// GPS-Daten in den Katalog kamen). Nutzt denselben 1-MiB-Kopf-Leser wie [`read`],
/// liest also bei RAWs ohne GPS nicht die gesamte Datei.
pub fn read_gps(path: &Path) -> Option<(f64, f64)> {
    read_exif(path).and_then(|m| m.gps)
}

/// `2024:06:01 14:03:22` → `2024-06-01T14:03:22`
fn exif_date_to_iso(s: &str) -> Option<String> {
    let s = s.trim();
    if s.len() < 19 || s.starts_with("0000") {
        return None;
    }
    // Kaputte EXIF-Daten können Nicht-ASCII-Zeichen enthalten; dann fielen die
    // Byte-Grenzen unten mitten in ein Zeichen (Panik, Scan des Ordners bricht ab)
    let b = s.as_bytes();
    if !b[..19].is_ascii() || b[4] != b':' || b[7] != b':' {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && digits(11..13)
        && digits(14..16)
        && digits(17..19))
    {
        return None;
    }
    Some(format!(
        "{}-{}-{}T{}",
        &s[0..4],
        &s[5..7],
        &s[8..10],
        &s[11..19]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_dates_never_panic() {
        assert_eq!(
            exif_date_to_iso("2024:06:01 14:03:22").as_deref(),
            Some("2024-06-01T14:03:22")
        );
        assert_eq!(exif_date_to_iso("2024:06:\u{FFFD}1 14:03:22"), None);
        assert_eq!(exif_date_to_iso("2024:06:01 14:0\u{FFFD}:22xx"), None);
        assert_eq!(exif_date_to_iso("    :  :     :  :  "), None);
        assert_eq!(exif_date_to_iso("0000:00:00 00:00:00"), None);
    }

    /// TIFF mit Mini-Thumbnail in IFD0 und Vollbild im SubIFD (wie NEF).
    fn fake_raw(le: bool) -> Vec<u8> {
        let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let entry = |tag: u16, typ: u16, val: u32| {
            let mut e = Vec::new();
            e.extend(w16(tag));
            e.extend(w16(typ));
            e.extend(w32(1));
            if typ == 3 {
                e.extend(w16(val as u16));
                e.extend([0, 0]);
            } else {
                e.extend(w32(val));
            }
            e
        };
        let mut d = if le { b"II".to_vec() } else { b"MM".to_vec() };
        d.extend(w16(42));
        d.extend(w32(8));
        // IFD0 bei 8: Thumbnail 160×120 (Subfile 1), SubIFD → 100
        d.extend(w16(4));
        d.extend(entry(0x00FE, 4, 1));
        d.extend(entry(0x0100, 3, 160));
        d.extend(entry(0x0101, 3, 120));
        d.extend(entry(0x014A, 4, 100));
        d.extend(w32(0));
        d.resize(100, 0);
        // SubIFD: 6048×4024, Subfile 0
        d.extend(w16(3));
        d.extend(entry(0x00FE, 4, 0));
        d.extend(entry(0x0100, 4, 6048));
        d.extend(entry(0x0101, 4, 4024));
        d.extend(w32(0));
        d
    }

    #[test]
    fn raw_dims_come_from_sub_ifds() {
        assert_eq!(tiff_raw_dims_in(&fake_raw(true)), Some((6048, 4024)));
        assert_eq!(tiff_raw_dims_in(&fake_raw(false)), Some((6048, 4024)));
        assert_eq!(tiff_raw_dims_in(b"kein tiff"), None);
        // Abgeschnittene Datei: kein Absturz
        assert_eq!(tiff_raw_dims_in(&fake_raw(true)[..60]), None);
    }

    /// RW2 und ORF: TIFF mit eigener Kennung, Ausrichtung in IFD0
    #[test]
    fn rw2_and_orf_orientation() {
        let raw = |magic: &[u8; 4], le: bool| {
            let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
            let mut d = magic.to_vec();
            d.extend(if le {
                8u32.to_le_bytes()
            } else {
                8u32.to_be_bytes()
            });
            d.extend(w16(1));
            d.extend(w16(0x0112));
            d.extend(w16(3));
            d.extend(if le {
                1u32.to_le_bytes()
            } else {
                1u32.to_be_bytes()
            });
            d.extend(w16(6));
            d.extend([0, 0, 0, 0, 0, 0]);
            d
        };
        for (magic, le) in [(b"IIU\0", true), (b"IIRO", true), (b"MMOR", false)] {
            let m = exif_from(&mut std::io::Cursor::new(raw(magic, le)));
            assert_eq!(m.and_then(|m| m.orientation), Some(6), "{magic:?}");
        }
    }

    #[test]
    fn exif_dates() {
        assert_eq!(
            exif_date_to_iso("2024:06:01 14:03:22").as_deref(),
            Some("2024-06-01T14:03:22")
        );
        assert_eq!(exif_date_to_iso("0000:00:00 00:00:00"), None);
        assert_eq!(exif_date_to_iso("kaputt"), None);
    }

    #[test]
    fn hash_detects_changes_but_not_renames() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.bin");
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&a, &data).unwrap();
        let h1 = quick_hash(&a).unwrap();

        let b = d.path().join("b.bin");
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(quick_hash(&b).unwrap(), h1);

        let mut changed = data.clone();
        changed[10] ^= 0xff;
        std::fs::write(&b, &changed).unwrap();
        assert_ne!(quick_hash(&b).unwrap(), h1);
    }

    /// Synthetisches TIFF mit Datum und optional GPS am Anfang oder hinter 1 MiB.
    fn tiff_with_exif(at_offset: usize, with_gps: bool) -> Vec<u8> {
        use exif::{Field, In, Rational, Tag, Value};
        let mut w = exif::experimental::Writer::new();
        let date = Field {
            tag: Tag::DateTimeOriginal,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"2026:10:11 14:32:10".to_vec()]),
        };
        w.push_field(&date);
        let lat_ref = Field {
            tag: Tag::GPSLatitudeRef,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"N".to_vec()]),
        };
        let lat = Field {
            tag: Tag::GPSLatitude,
            ifd_num: In::PRIMARY,
            value: Value::Rational(vec![
                Rational { num: 48, denom: 1 },
                Rational { num: 8, denom: 1 },
                Rational { num: 0, denom: 1 },
            ]),
        };
        let lon_ref = Field {
            tag: Tag::GPSLongitudeRef,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"E".to_vec()]),
        };
        let lon = Field {
            tag: Tag::GPSLongitude,
            ifd_num: In::PRIMARY,
            value: Value::Rational(vec![
                Rational { num: 11, denom: 1 },
                Rational { num: 34, denom: 1 },
                Rational { num: 0, denom: 1 },
            ]),
        };
        if with_gps {
            w.push_field(&lat_ref);
            w.push_field(&lat);
            w.push_field(&lon_ref);
            w.push_field(&lon);
        }
        let mut raw = std::io::Cursor::new(Vec::new());
        w.write(&mut raw, false).unwrap();
        let mut d = raw.into_inner();
        if at_offset == 0 {
            // 2 MiB Nullbytes als „RAW-Sensordaten“ anhängen
            d.resize(2 << 20, 0);
            return d;
        }
        // IFD0 + Werte hinter `at_offset` schieben (wie TIFF mit IFD am Dateiende)
        let mut shifted = vec![0u8; at_offset + d.len()];
        shifted[0..4].copy_from_slice(&d[0..4]);
        let ifd0 = u32::from_be_bytes(d[4..8].try_into().unwrap()) + at_offset as u32;
        shifted[4..8].copy_from_slice(&ifd0.to_be_bytes());
        // Alle Offsets im Writer-Block um `at_offset` anheben
        let mut body = d.clone();
        fn patch_ifd(buf: &mut [u8], ofs: usize, delta: u32) {
            let n = u16::from_be_bytes(buf[ofs..ofs + 2].try_into().unwrap()) as usize;
            for i in 0..n {
                let e = ofs + 2 + i * 12;
                let tag = u16::from_be_bytes(buf[e..e + 2].try_into().unwrap());
                let typ = u16::from_be_bytes(buf[e + 2..e + 4].try_into().unwrap());
                let count = u32::from_be_bytes(buf[e + 4..e + 8].try_into().unwrap()) as usize;
                let elem = match typ {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 => 4,
                    5 | 10 | 12 => 8,
                    _ => 0,
                };
                if tag == 0x8769 || tag == 0x8825 {
                    let target = u32::from_be_bytes(buf[e + 8..e + 12].try_into().unwrap());
                    patch_ifd(buf, target as usize, delta);
                    buf[e + 8..e + 12].copy_from_slice(&(target + delta).to_be_bytes());
                } else if elem * count > 4 {
                    let v = u32::from_be_bytes(buf[e + 8..e + 12].try_into().unwrap());
                    buf[e + 8..e + 12].copy_from_slice(&(v + delta).to_be_bytes());
                }
            }
        }
        patch_ifd(&mut body, 8, at_offset as u32);
        shifted[at_offset + 8..].copy_from_slice(&body[8..]);
        shifted
    }

    #[test]
    fn tiff_head_first_skips_body_even_without_gps() {
        for with_gps in [true, false] {
            let file = tiff_with_exif(0, with_gps);
            let mut cur = std::io::Cursor::new(file);
            let m = exif_from(&mut cur).expect("EXIF im Kopf");
            assert_eq!(m.captured_at.as_deref(), Some("2026-10-11T14:32:10"));
            assert_eq!(m.gps.is_some(), with_gps);
            // Hat den 2-MiB-Körper nicht eingelesen
            assert!(
                cur.position() <= exif_guard::TIFF_HEAD_BYTES as u64,
                "gelesen: {} Bytes",
                cur.position()
            );
        }
    }

    #[test]
    fn tiff_trailing_ifd_falls_back_to_full_file() {
        let file = tiff_with_exif(1_500_000, true);
        let mut cur = std::io::Cursor::new(file);
        let m = exif_from(&mut cur).expect("EXIF im Dateiende");
        assert_eq!(m.captured_at.as_deref(), Some("2026-10-11T14:32:10"));
        let (lat, lon) = m.gps.expect("GPS im Dateiende");
        assert!((lat - 48.133333).abs() < 1e-4);
        assert!((lon - 11.566667).abs() < 1e-4);
    }
}
