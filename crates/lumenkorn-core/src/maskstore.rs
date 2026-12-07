//! Ablage der KI-Masken als 8-Bit-PNG im Datenordner, z. B.
//! `<daten>/masken/42-sky-18f3a.png`.
//!
//! Masken sind Teil einer Bearbeitung, aber teuer zu berechnen. Deshalb liegt
//! das Pixelergebnis als Datei vor, während die Bearbeitung nur die ID und die
//! Eingaben (Klickpunkte) speichert.
//!
//! Ebenso die Oberflächenkarten der Neubelichtung (`<id>-licht-<zeit>.png`,
//! 16-Bit-RGBA, siehe [`lumenkorn_develop::relight::GeoMap`]).

use crate::LockExt;
use crate::error::{Error, Result};
use lumenkorn_develop::relight::GeoMap;
use lumenkorn_develop::{GrayMask, MaskSource};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const CACHE: usize = 12;
/// Oberflächenkarten im Speicher (je ~10 MB bei 1024 px)
const GEO_CACHE: usize = 3;

#[derive(Debug)]
pub struct MaskFiles {
    dir: PathBuf,
    cache: Mutex<Vec<(String, Arc<GrayMask>)>>,
    geo: Mutex<Vec<(String, Arc<GeoMap>)>>,
}

impl MaskFiles {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            cache: Mutex::default(),
            geo: Mutex::default(),
        }
    }

    /// Zwischenspeicher leeren (Dateien bleiben).
    pub fn clear_cache(&self) {
        self.cache.locked().clear();
        self.geo.locked().clear();
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn valid(id: &str) -> bool {
        !id.is_empty()
            && id.len() < 100
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }

    pub fn path(&self, id: &str) -> Option<PathBuf> {
        Self::valid(id).then(|| self.dir.join(format!("{id}.png")))
    }

    /// Neue, eindeutige Masken-ID.
    pub fn new_id(image_id: i64, kind: &str) -> String {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_micros())
            .unwrap_or(0);
        let kind: String = kind
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(12)
            .collect();
        format!("{image_id}-{kind}-{t:x}")
    }

    /// Speichert (oder ersetzt) eine Maske.
    pub fn put(&self, id: &str, mask: &image::GrayImage) -> Result<()> {
        let path = self.path(id).ok_or_else(|| {
            Error::Invalid(lumenkorn_develop::tr!(
                "ungültige Masken-ID {id}",
                "invalid mask ID {id}"
            ))
        })?;
        std::fs::create_dir_all(&self.dir)?;
        // Das Format steht fest (PNG), der Temp-Name hat keine passende Endung
        lumenkorn_develop::fsutil::write_atomic_with(&path, |tmp| {
            mask.save_with_format(tmp, image::ImageFormat::Png)
                .map_err(std::io::Error::other)
        })?;
        let mut c = self.cache.locked();
        c.retain(|(k, _)| k != id);
        c.insert(0, (id.to_string(), Arc::new(GrayMask::from_image(mask))));
        c.truncate(CACHE);
        Ok(())
    }

    /// Speichert eine Oberflächenkarte der Neubelichtung.
    pub fn put_geometry(&self, id: &str, map: &GeoMap) -> Result<()> {
        let path = self.path(id).ok_or_else(|| {
            Error::Invalid(lumenkorn_develop::tr!(
                "ungültige Masken-ID {id}",
                "invalid mask ID {id}"
            ))
        })?;
        std::fs::create_dir_all(&self.dir)?;
        let img = map.encode();
        lumenkorn_develop::fsutil::write_atomic_with(&path, |tmp| {
            img.save_with_format(tmp, image::ImageFormat::Png)
                .map_err(std::io::Error::other)
        })?;
        let mut c = self.geo.locked();
        c.retain(|(k, _)| k != id);
        c.insert(0, (id.to_string(), Arc::new(map.clone())));
        c.truncate(GEO_CACHE);
        Ok(())
    }

    /// Liest eine Oberflächenkarte (PNG mit 16 Bit je Kanal, höchstens
    /// [`lumenkorn_develop::relight::MAX_EDGE`] je Kante).
    fn read_geometry(path: &Path) -> Option<GeoMap> {
        let mut r = image::ImageReader::open(path).ok()?;
        r.set_format(image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(lumenkorn_develop::relight::MAX_EDGE as u32);
        limits.max_image_height = Some(lumenkorn_develop::relight::MAX_EDGE as u32);
        r.limits(limits);
        let img = r.decode().ok()?;
        GeoMap::decode(&img.to_rgba16())
    }
}

impl MaskSource for MaskFiles {
    fn get(&self, id: &str) -> Option<Arc<GrayMask>> {
        {
            let mut c = self.cache.locked();
            if let Some(pos) = c.iter().position(|(k, _)| k == id) {
                let e = c.remove(pos);
                let m = e.1.clone();
                c.insert(0, e);
                return Some(m);
            }
        }
        let img = image::open(self.path(id)?).ok()?.to_luma8();
        let m = Arc::new(GrayMask::from_image(&img));
        let mut c = self.cache.locked();
        c.insert(0, (id.to_string(), m.clone()));
        c.truncate(CACHE);
        Some(m)
    }

    fn geometry(&self, id: &str) -> Option<Arc<GeoMap>> {
        {
            let mut c = self.geo.locked();
            if let Some(pos) = c.iter().position(|(k, _)| k == id) {
                let e = c.remove(pos);
                let m = e.1.clone();
                c.insert(0, e);
                return Some(m);
            }
        }
        // Ohne Sperre lesen (PNG dekodieren dauert)
        let m = Arc::new(Self::read_geometry(&self.path(id)?)?);
        let mut c = self.geo.locked();
        c.retain(|(k, _)| k != id);
        c.insert(0, (id.to_string(), m.clone()));
        c.truncate(GEO_CACHE);
        Some(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_and_rejects_unsafe_ids() {
        let d = tempfile::tempdir().unwrap();
        let store = MaskFiles::new(d.path().join("masken"));
        let id = MaskFiles::new_id(7, "sky");
        let img =
            image::GrayImage::from_fn(8, 4, |x, _| image::Luma([if x < 4 { 255 } else { 0 }]));
        store.put(&id, &img).unwrap();
        let fresh = MaskFiles::new(d.path().join("masken"));
        let m = fresh.get(&id).unwrap();
        assert!(m.sample(0.1, 0.5) > 0.99 && m.sample(0.9, 0.5) < 0.01);
        assert!(store.put("../x", &img).is_err());
        assert!(fresh.get("../../etc/passwd").is_none());
    }

    #[test]
    fn stores_surface_maps() {
        let d = tempfile::tempdir().unwrap();
        let store = MaskFiles::new(d.path().join("masken"));
        let id = MaskFiles::new_id(7, "licht");
        let map = GeoMap {
            width: 3,
            height: 2,
            texels: (0..6)
                .map(|i| [0.1 * i as f32, -0.2, 1.0 + i as f32, 1.0])
                .collect(),
        };
        store.put_geometry(&id, &map).unwrap();
        let fresh = MaskFiles::new(d.path().join("masken"));
        let back = fresh.geometry(&id).unwrap();
        assert_eq!((back.width, back.height), (3, 2));
        assert!((back.texels[5][2] - 6.0).abs() < 0.01);
        assert!(fresh.geometry("7-licht-fehlt").is_none());
        assert!(store.put_geometry("../x", &map).is_err());
    }
}
