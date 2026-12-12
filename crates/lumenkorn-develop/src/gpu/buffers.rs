//! GPU-Pufferverwaltung, Bild-Fingerabdruck (`ImageKey`) und paralleles
//! Umpacken für Hochladen und Rücklesen.

use crate::image_f32::ImageF32;
use crate::relight::GeoMap;
use std::sync::{Arc, Mutex, OnceLock};
use wgpu::Buffer;

/// Größte Helligkeitskarte (Klarheit, siehe `pipeline::DETAIL_MAP`)
pub(super) const MAP_CAP: usize = crate::pipeline::DETAIL_MAP.0 * crate::pipeline::DETAIL_MAP.0;
const _: () = assert!(
    crate::pipeline::DETAIL_MAP.0 >= crate::pipeline::BASE_MAP.0
        && crate::pipeline::DETAIL_MAP.0 >= crate::pipeline::DEHAZE_MAP.0,
    "MAP_CAP muss die größte Karte fassen"
);

/// Größere Sätze bleiben bis hierhin für die Zoomansicht erhalten (sonst
/// würde jedes Verschieben bei 100 % Gigabytes neu anlegen und hochladen);
/// freigegeben werden sie beim Verlassen des Entwickelns bzw. nach dem Export.
pub(super) const KEEP_LARGE_MAX: usize = 64 << 20;

/// Pixel je Hochlade-Block: 64 MB RGBA-f32.
pub(super) const UPLOAD_BLOCK: usize = (64 << 20) / 16;

/// Zahl der Stichproben für [`image_key`].
const KEY_SAMPLES: usize = 4096;

pub(super) struct ImgBuf {
    pub(super) buf: Buffer,
    pub(super) key: Option<ImageKey>,
}

/// Puffersatz für Bilder bis `cap` Pixel.
pub(super) struct Bufs {
    pub(super) cap: usize,
    pub(super) src: ImgBuf,
    pub(super) dn: Option<ImgBuf>,
    pub(super) img: Buffer,
    pub(super) loc: Buffer,
    pub(super) tmp: Buffer,
    pub(super) y: Buffer,
    pub(super) packed: Buffer,
    /// Rücklesepuffer, erst bei Bedarf in der nötigen Größe angelegt (8-Bit-
    /// Vorschau 4 Byte je Pixel, Float-Export 16) und nur zum Vergrößern neu erstellt.
    pub(super) staging: Mutex<Option<(Buffer, u64)>>,
    pub(super) used: u64,
}

pub(super) struct State {
    pub(super) sets: Vec<Bufs>,
    pub(super) maps: [Buffer; 3],
    pub(super) uniform: Option<(Buffer, u64)>,
    pub(super) alphas: Vec<(Arc<Vec<f32>>, Buffer)>,
    /// Tabelle der Gradationskurve (`curve::CurveLut`) und ihr Puffer
    pub(super) curve: Option<(Vec<f32>, Buffer)>,
    /// Oberflächenkarte der Neubelichtung und ihr Puffer
    pub(super) geo: Option<(Arc<GeoMap>, Buffer)>,
    /// Lampen der Neubelichtung (`relight::Setup::lights`) und ihr Puffer
    pub(super) lights: Option<(Vec<f32>, Buffer)>,
    /// Schattenfelder der Lampen (`relight::Setup::shadows`), hintereinander
    pub(super) shadows: Option<(Vec<Arc<Vec<f32>>>, Buffer)>,
    pub(super) tick: u64,
}

/// Erkennt, ob ein Quellbild schon auf der GPU liegt.
///
/// Adresse und Größe allein genügen nicht: Ein freigegebener großer Puffer
/// wird oft für das nächste gleich große Bild wiederverwendet. Deshalb gehören
/// dazu (a) Stichproben über das *ganze* Bild – verschiedene Fotos (Serien mit
/// gleichem Himmel) unterscheiden sich durch Rauschen praktisch überall – und
/// (b) eine Kennung des Aufrufers (`ident`, 0 = keine). Die braucht es für
/// Fassungen, die sich nur in einem kleinen Bereich unterscheiden, den keine
/// Stichprobe sicher trifft: Die Pipeline vergibt jeder neu erzeugten
/// reparierten Quelle eine fortlaufende Nummer (`pipeline::repaired_source`).
/// Ein vollständiger Inhalts-Hash wäre bei jedem Reglerzug zu teuer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ImageKey(usize, usize, usize, u64, u64);

pub(crate) fn image_key(img: &ImageF32, ident: u64) -> ImageKey {
    let n = img.data.len();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    if n > 0 {
        // Gleichmäßig über alle Zeilen verteilt, je Abschnitt leicht versetzt
        // (sonst träfen die Proben bei passender Breite immer dieselbe Spalte).
        let step = n.div_ceil(KEY_SAMPLES).max(1);
        for k in 0..KEY_SAMPLES.min(n) {
            let i = (k * step + (k * 7919) % step).min(n - 1);
            for v in img.data[i] {
                h = (h ^ v.to_bits() as u64).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    ImageKey(img.data.as_ptr() as usize, img.width, img.height, h, ident)
}

/// Rückt den Eintrag `pos` ans Ende (zuletzt benutzt).
pub(super) fn touch<T>(v: &mut Vec<T>, pos: usize) {
    let e = v.remove(pos);
    v.push(e);
}

/// Behält vom Ende her (zuletzt benutzt) so viele Einträge, wie in `limit`
/// Bytes passen; ältere am Anfang fallen weg.
pub(super) fn evict_oldest<T>(v: &mut Vec<T>, size: impl Fn(&T) -> usize, limit: usize) {
    let mut bytes = 0usize;
    let keep_from = v
        .iter()
        .rposition(|e| {
            bytes += size(e);
            bytes > limit
        })
        .map_or(0, |i| i + 1);
    v.drain(..keep_from);
}

pub(super) fn storage(device: &wgpu::Device, label: &str, bytes: u64) -> Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.max(16),
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// Sperrt `m`. Ist die Sperre vergiftet (ein Panic beim Hochladen oder
/// Auslesen), kann der Inhalt halb beschrieben sein: `reset` verwirft ihn,
/// damit der nächste Lauf alles sauber neu anlegt.
pub(super) fn lock_or_reset<T>(
    m: &Mutex<T>,
    reset: impl FnOnce(&mut T),
) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(e) => {
            log::warn!("GPU-Zustand war vergiftet, Puffer werden neu angelegt");
            let mut g = e.into_inner();
            reset(&mut g);
            m.clear_poison();
            g
        }
    }
}

impl State {
    /// Verwirft alle zwischengespeicherten Puffer (nach einem Panic).
    pub(super) fn reset(&mut self) {
        self.sets.clear();
        self.alphas.clear();
        self.uniform = None;
        self.curve = None;
        self.geo = None;
        self.lights = None;
        self.shadows = None;
    }

    /// Puffersatz für mindestens `n` Pixel (wiederverwendet oder neu).
    pub(super) fn set_for(&mut self, device: &wgpu::Device, n: usize, max_binding: u64) -> usize {
        self.tick += 1;
        let tick = self.tick;
        if let Some(i) = self
            .sets
            .iter()
            .enumerate()
            // Nicht viel größer als nötig: Ein 60-MP-Satz soll kein Thumbnail
            // bedienen (die Mindestgröße eines Satzes ist 1 Mi Pixel).
            .filter(|(_, s)| s.cap >= n && s.cap <= 4 * n.max(1 << 20))
            .min_by_key(|(_, s)| s.cap)
            .map(|(i, _)| i)
        {
            self.sets[i].used = tick;
            return i;
        }
        // Vorschau (≈3 MP) und Thumbnails (<1 MP) behalten je einen Satz.
        if self.sets.len() >= 2 {
            let lru = (0..self.sets.len())
                .min_by_key(|i| self.sets[*i].used)
                .unwrap();
            self.sets.remove(lru);
        }
        let cap = if n <= 1 << 20 {
            1 << 20
        } else {
            n.next_multiple_of(1 << 18)
        };
        // Aufrunden darf die Puffergrenze der Karte nicht sprengen
        let cap = if (cap as u64) * 16 > max_binding {
            n
        } else {
            cap
        };
        let v4 = (cap * 16) as u64;
        let f = (cap * 4) as u64;
        self.sets.push(Bufs {
            cap,
            src: ImgBuf {
                buf: storage(device, "quelle", v4),
                key: None,
            },
            dn: None,
            img: storage(device, "bild", v4),
            loc: storage(device, "ebene", v4),
            tmp: storage(device, "tmp", v4),
            y: storage(device, "helligkeit", f),
            packed: storage(device, "rgba8", f),
            staging: Mutex::new(None),
            used: tick,
        });
        self.sets.len() - 1
    }
}

/// Teilt `out` (je Einheit `ko` Elemente) und `inp` (je Einheit `ki`) in
/// gleich große Stücke und rechnet sie auf einem eigenen kleinen Thread-Pool um.
///
/// Bewusst eigener Pool statt des globalen rayon-Pools: Hochladen und Rücklesen
/// laufen unter der Zustandssperre, und im globalen Pool könnte ein wartender
/// Thread eine andere Render-Aufgabe übernehmen, die dieselbe Sperre will
/// (Deadlock). Ein eigener fester Pool verhindert das und spart gegenüber
/// `std::thread::scope` das ständige Erzeugen neuer OS-Threads pro Frame.
pub(super) fn par_scoped<T: Send, U: Sync>(
    out: &mut [T],
    ko: usize,
    inp: &[U],
    ki: usize,
    f: impl Fn(&mut [T], &[U]) + Sync,
) {
    let units = (out.len() / ko).min(inp.len() / ki);
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 8)
        .min(units.div_ceil(1 << 16))
        .max(1);
    if threads == 1 {
        f(out, inp);
        return;
    }
    static PACK_POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    let pool = PACK_POOL.get_or_init(|| {
        let n = std::thread::available_parallelism()
            .map_or(2, |v| v.get())
            .clamp(2, 8);
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .thread_name(|i| format!("lumenkorn-gpu-pack-{i}"))
            .build()
            .ok()
    });
    let per = units.div_ceil(threads);
    if let Some(pool) = pool {
        pool.scope(|sc| {
            for (o, i) in out.chunks_mut(per * ko).zip(inp.chunks(per * ki)) {
                let f = &f;
                sc.spawn(move |_| f(o, i));
            }
        });
    } else {
        f(out, inp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gleicher Puffer (also gleiche Adresse), neuer Inhalt nur in der unteren
    /// Bildhälfte – etwa ein anderes Foto einer Serie mit gleichem Himmel.
    #[test]
    fn image_key_sees_changes_outside_top_strip() {
        let mut img = ImageF32::from_fn(2000, 1000, |x, y| [x as f32, y as f32, 0.5]);
        let a = image_key(&img, 0);
        for p in &mut img.data[600 * 2000..] {
            p[2] = 0.25;
        }
        let b = image_key(&img, 0);
        assert_eq!(a.0, b.0, "Testaufbau: gleiche Adresse");
        assert_ne!(a, b);
    }

    /// Fassungen, die sich nur in einem kleinen Flicken unterscheiden, trennt
    /// erst die Kennung des Aufrufers.
    #[test]
    fn image_key_includes_identity() {
        let img = ImageF32::from_fn(64, 64, |x, y| [x as f32, y as f32, 0.0]);
        assert_eq!(image_key(&img, 3), image_key(&img, 3));
        assert_ne!(image_key(&img, 3), image_key(&img, 4));
    }

    #[test]
    fn mask_cache_keeps_most_recent() {
        // Einträge (Name, Bytes); hinten = zuletzt benutzt
        let mut v = vec![("alt", 300), ("mittel", 300), ("neu", 300)];
        evict_oldest(&mut v, |e| e.1, 700);
        assert_eq!(v, [("mittel", 300), ("neu", 300)]);
        // Wiederbenutzt rückt ans Ende und überlebt
        let mut v = vec![("a", 300), ("b", 300), ("c", 300)];
        touch(&mut v, 0);
        evict_oldest(&mut v, |e| e.1, 700);
        assert_eq!(v, [("c", 300), ("a", 300)]);
        // Alles passt: nichts fällt weg
        let mut v = vec![("a", 1), ("b", 1)];
        evict_oldest(&mut v, |e| e.1, 2);
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn poisoned_state_is_reset() {
        let m = Mutex::new(vec![1, 2, 3]);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = m.lock().unwrap();
            panic!("Hochladen abgestürzt");
        }));
        assert!(m.is_poisoned());
        assert!(lock_or_reset(&m, |v| v.clear()).is_empty());
        assert!(!m.is_poisoned());
        // Ohne Vergiftung bleibt der Inhalt
        m.lock().unwrap().push(7);
        assert_eq!(*lock_or_reset(&m, |v| v.clear()), vec![7]);
    }
}
