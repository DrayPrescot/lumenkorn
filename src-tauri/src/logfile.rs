//! Protokoll in eine Datei (`<daten>/lumenkorn.log`) und auf stderr.
//!
//! Unter Windows hat die Release-App kein Konsolenfenster – ohne Datei gingen
//! Fehlermeldungen verloren. Rust-Paniken landen mit Rückverfolgung ebenfalls
//! im Protokoll.

use lumenkorn_core::LockExt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static FILE: OnceLock<Mutex<(Option<File>, u64)>> = OnceLock::new();
static PATH: OnceLock<PathBuf> = OnceLock::new();
const MAX_SIZE: u64 = 5 << 20;

pub fn path() -> Option<&'static Path> {
    PATH.get().map(PathBuf::as_path)
}

fn open_log_file(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

struct Tee;

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Some(slot) = FILE.get() {
            let mut guard = slot.locked();
            if guard.1.saturating_add(buf.len() as u64) > MAX_SIZE
                && let Some(p) = PATH.get()
            {
                if let Some(mut old) = guard.0.take() {
                    let _ = old.flush();
                }
                let backup = p.with_file_name("lumenkorn.log.1");
                let _ = std::fs::remove_file(&backup);
                let _ = std::fs::rename(p, &backup);
                guard.0 = open_log_file(p).ok();
                guard.1 = 0;
            }
            if let Some(f) = guard.0.as_mut()
                && f.write_all(buf).is_ok()
            {
                guard.1 = guard.1.saturating_add(buf.len() as u64);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(slot) = FILE.get()
            && let Some(f) = slot.locked().0.as_mut()
        {
            let _ = f.flush();
        }
        Ok(())
    }
}

/// Logger und Panik-Aufzeichnung einrichten (so früh wie möglich).
pub fn init() {
    // Ohne Belang und bei jedem Start bzw. RAW wiederholt: Vulkan-Loader
    // (Registry-Einträge für Layer) und rawlers TIFF-Leser (fehlerhafte
    // Hersteller-Tags, die er selbst übergeht – mit Backtrace).
    env_logger::Builder::from_env(
        env_logger::Env::default()
            .default_filter_or("info,wgpu_hal::vulkan::instance=error,rawler::formats::tiff=off"),
    )
    .target(env_logger::Target::Pipe(Box::new(Tee)))
    .init();

    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current()
            .name()
            .unwrap_or("unbenannt")
            .to_string();
        let bt = std::backtrace::Backtrace::force_capture();
        log::error!("Rust-Panik im Thread „{thread}“: {info}\n{bt}");
        default(info);
    }));
}

/// Ab jetzt auch in die Datei schreiben. Große Protokolle werden einmal
/// rotiert (`lumenkorn.log.1`).
pub fn open(data_dir: &Path) {
    let path = data_dir.join("lumenkorn.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = std::fs::rename(&path, data_dir.join("lumenkorn.log.1"));
    }
    match open_log_file(&path) {
        Ok(f) => {
            let size = f.metadata().map(|m| m.len()).unwrap_or(0);
            let _ = FILE.set(Mutex::new((Some(f), size)));
            let _ = PATH.set(path);
            log::info!(
                "Lumenkorn {} startet ({} {})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            );
        }
        Err(e) => log::warn!("Protokolldatei {} nicht nutzbar: {e}", path.display()),
    }
}
