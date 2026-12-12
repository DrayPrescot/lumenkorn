//! Lumenkorn-Entwicklung.
//!
//! Non-destruktiv: Die Originaldatei wird nur gelesen. Eine Bearbeitung ist ein
//! [`DevelopParams`]-Satz, der bei jeder Darstellung neu auf das Quellbild
//! angewendet wird.
//!
//! Ablauf:
//!
//! ```text
//! Datei ─▶ Source::load ─▶ lineares Float-RGB (Rec.709, szenenbezogen)
//!                              │   (für die Bearbeitung als Proxy, z. B. 2048 px)
//!                              ▼
//!                       pipeline::render(params)
//!                              │   Entrauschen/Reparaturen → Weißabgleich → Belichtung
//!                              │   → Basiskurve → Tonwerte → Farbe → HSL → Masken
//!                              │   → Schärfe → Geometrie (Einzelheiten: [`pipeline`])
//!                              ▼
//!                       Anzeige-RGB (sRGB-kodiert, 0..1) ─▶ JPEG / 16-Bit-TIFF
//! ```
//!
//! Die Pipeline läuft auf der CPU (Rayon) und – wenn eingeschaltet – auf der
//! Grafikkarte ([`gpu`], wgpu-Compute-Shader mit denselben Formeln).
//! [`render_auto`] wählt und fällt bei GPU-Problemen auf die CPU zurück.

pub mod archive;
pub mod auto;
pub mod capture_sharpen;
pub mod color;
pub mod curve;
pub mod denoised;
pub mod dng;
pub(crate) mod dt;
mod embed;
mod error;
pub mod exr_io;
pub mod fsutil;
pub mod geometry;
pub mod gpu;
pub mod guided;
pub mod i18n;
mod image_f32;
pub mod lens;
pub mod lensfun;
mod local;
pub mod masks;
pub mod merge;
#[cfg(test)]
mod mirrors;
pub mod output;
pub mod params;
pub mod pipeline;
pub mod raster;
pub mod relight;
pub mod repair;
pub mod retouch;
pub mod source;
pub mod style;
pub mod superres;
pub mod tiff_dims;
pub mod wb;

pub use error::{Error, Result};

/// Sperren ohne Abbruch bei einer „vergifteten“ Sperre. Stürzt ein Auftrag ab,
/// während er eine Sperre hält, bleibt der Zustand nutzbar (z. B. Caches oder
/// SQLite-Verbindungen mit zurückgerollter Transaktion) statt bis zum Neustart
/// jeden weiteren Zugriff abstürzen zu lassen.
pub trait LockExt<T> {
    fn locked(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> LockExt<T> for std::sync::Mutex<T> {
    fn locked(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Gegenstück zu [`LockExt`] für [`std::sync::RwLock`].
pub trait RwLockExt<T> {
    fn read_locked(&self) -> std::sync::RwLockReadGuard<'_, T>;
    fn write_locked(&self) -> std::sync::RwLockWriteGuard<'_, T>;
}

impl<T> RwLockExt<T> for std::sync::RwLock<T> {
    fn read_locked(&self) -> std::sync::RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write_locked(&self) -> std::sync::RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(|e| e.into_inner())
    }
}

/// Zwischenspeicher bis zu dieser Größe (Pixel, ~12,6 MP) gelten als „klein“
/// (Vorschau, Thumbnails) und überleben [`release_large_caches`].
pub(crate) const LARGE_PIXELS: usize = 12 << 20;

static LOW_MEMORY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Speicher-Sparmodus für Rechner mit wenig Arbeitsspeicher: Zwischenspeicher
/// fassen weniger, Modelle und Bilder werden früher losgelassen, es wird
/// weniger gleichzeitig dekodiert. Kostet etwas Geschwindigkeit beim
/// Hin- und Herwechseln.
pub fn set_low_memory(on: bool) {
    LOW_MEMORY.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Ist der Speicher-Sparmodus an? (siehe [`set_low_memory`])
pub fn low_memory() -> bool {
    LOW_MEMORY.load(std::sync::atomic::Ordering::Relaxed)
}

/// Gibt alle Zwischenspeicher der Bildbearbeitung frei (reparierte Quelle,
/// Masken, GPU-Puffer). Für das Verlassen des Entwickeln-Modus: Danach
/// dauert das erste Rendern etwas länger, der Speicher ist aber wieder frei.
pub fn release_caches() {
    pipeline::release_cache();
    masks::release_cache();
    relight::release_cache();
    gpu::trim();
}

/// Nach einem Export: nur die großen Zwischenspeicher freigeben. Die der
/// Vorschau bleiben – wer währenddessen weiterbearbeitet, merkt nichts.
pub fn release_large_caches() {
    pipeline::release_large();
    masks::release_large();
    gpu::trim_large();
}
pub use image_f32::ImageF32;
pub use lens::{LensProfile, LensSummary};
pub use masks::{GrayMask, MaskSource, NoMasks};
pub use params::{
    ColorGrade, ColorSample, Crop, DenoiseRef, DevelopParams, GradeWheel, HSL_BANDS, Hsl, Light,
    LocalAdjust, MaskLayer, MaskShape, PromptPoint, Relight, RepairLayer, RepairMethod, Stroke,
    ToneCurve, TransferGroups,
};
pub use pipeline::{RenderOptions, render, render_auto, render_auto_rgb8, render_with};
pub use source::{Source, SourceKind};
