//! Eigenes URL-Schema `lw://` für Bilder.
//!
//! Das Frontend lädt Bilder als `<img src="lw://localhost/thumb/42">`
//! (unter Windows/Android `http://lw.localhost/thumb/42`). So fließen keine
//! Bilddaten durch die JSON-IPC, und der Browser-Cache greift.
//! Fehlt ein Bild, wird es bei Bedarf erzeugt.
//!
//! Routen:
//! - `thumb/{id}`, `preview/{id}`: Thumbnail (512 px) und Vorschau (2048 px)
//!   aus dem Datei-Cache.
//! - `full/{id}`: volle Auflösung (Lupe, Vergleich), eigener Pool und eigener
//!   Speicher-Cache, siehe `serve_full`.
//! - `face/{id}`: Gesichtsvorschau der Personenerkennung.
//! - `tile/{z}/{x}/{y}`: Kartenkachel von OpenStreetMap (siehe `geo::tile`),
//!   eigener Pool mit zwei Plätzen (Vorgabe von OSM, blockiert keine Bilder).

use crate::AppState;
use lumenkorn_core::LockExt;
use lumenkorn_core::thumbs::{self, Variant};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder};

pub fn handle<R: tauri::Runtime>(
    ctx: UriSchemeContext<'_, R>,
    req: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    let path = req.uri().path().to_string();
    // Nur die eigene Oberfläche darf die Bilder per CORS lesen (Diashow-Video
    // lädt sie mit `crossOrigin` und zeichnet sie auf eine Leinwand)
    let cors = req
        .headers()
        .get(header::ORIGIN)
        .filter(|o| o.to_str().is_ok_and(is_app_origin))
        .cloned();
    let responder = CorsResponder {
        inner: responder,
        origin: cors,
    };

    // Dekodieren kann dauern – nie im Event-Loop. Feste Arbeiter statt eines
    // Threads je Anfrage (Scrollen durch 50 000 Fotos erzeugte Tausende), die
    // neueste Anfrage zuerst: Das sind die Bilder, die gerade sichtbar sind.
    // Volle Auflösung (bis ~1 GB je Bild) in einem eigenen Pool mit zwei Plätzen.
    let route = path.trim_start_matches('/');
    let pool = if route.starts_with("full/") {
        &FULL_POOL
    } else if route.starts_with("tile/") {
        &TILE_POOL
    } else {
        &POOL
    };
    pool.submit(Box::new(move |dropped| {
        if dropped {
            // Verdrängt: das Frontend wartet vermutlich nicht mehr
            responder.respond(status(StatusCode::SERVICE_UNAVAILABLE));
            return;
        }
        let state = app.state::<AppState>();
        match serve(&state, &path) {
            Served::Now(response) => responder.respond(response),
            Served::Develop(variant, job) => {
                let app = app.clone();
                DEVELOP_POOL.submit(Box::new(move |dropped| {
                    if dropped {
                        responder.respond(status(StatusCode::SERVICE_UNAVAILABLE));
                        return;
                    }
                    responder.respond(serve_developed(&app.state::<AppState>(), variant, &job));
                }));
            }
        }
    }));
}

/// Origins der eigenen Oberfläche: `tauri://localhost` (macOS, Linux),
/// `http(s)://tauri.localhost` (Windows, Android) und im Entwicklungsbuild der
/// Vite-Server aus `devUrl`. Andere Origins bekommen keine CORS-Freigabe.
fn is_app_origin(origin: &str) -> bool {
    matches!(
        origin,
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) || (cfg!(debug_assertions) && origin == "http://localhost:1420")
}

/// Antwortet und gibt einem erlaubten Origin dabei die CORS-Freigabe
struct CorsResponder {
    inner: UriSchemeResponder,
    origin: Option<header::HeaderValue>,
}

impl CorsResponder {
    fn respond(self, mut response: Response<Vec<u8>>) {
        if let Some(origin) = self.origin {
            let h = response.headers_mut();
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
            h.insert(header::VARY, header::HeaderValue::from_static("Origin"));
        }
        self.inner.respond(response);
    }
}

/// Antwort einer Bildanfrage
enum Served {
    Now(Response<Vec<u8>>),
    /// Das Foto muss dafür entwickelt werden: weiter in [`DEVELOP_POOL`]
    Develop(Variant, lumenkorn_core::catalog::ThumbJob),
}

/// Aufgabe; der Parameter ist `true`, wenn sie aus der Warteschlange verdrängt
/// wurde und nur noch abgewiesen werden soll.
type Task = Box<dyn FnOnce(bool) + Send>;

/// So viele Anfragen warten höchstens je Pool (die jüngsten bleiben). Das
/// reicht für ein volles Raster; ältere sind längst aus dem Bild gescrollt.
const QUEUE_MAX: usize = 600;

/// Kleiner Thread-Pool mit LIFO-Warteschlange.
struct Pool {
    threads: fn() -> usize,
    queue: Mutex<VecDeque<Task>>,
    ready: Condvar,
    started: std::sync::Once,
}

impl Pool {
    const fn new(threads: fn() -> usize) -> Self {
        Self {
            threads,
            queue: Mutex::new(VecDeque::new()),
            ready: Condvar::new(),
            started: std::sync::Once::new(),
        }
    }

    fn submit(&'static self, task: Task) {
        self.started.call_once(|| {
            for i in 0..(self.threads)() {
                let _ = std::thread::Builder::new()
                    .name(format!("lumenkorn-lw-{i}"))
                    .spawn(move || self.work());
            }
        });
        let dropped = {
            let mut q = self.queue.locked();
            q.push_back(task);
            (q.len() > QUEUE_MAX).then(|| q.pop_front()).flatten()
        };
        self.ready.notify_one();
        if let Some(old) = dropped {
            // Außerhalb der Sperre beantworten
            old(true);
        }
    }

    fn work(&'static self) {
        loop {
            let task = {
                let mut q = self.queue.locked();
                loop {
                    if let Some(t) = q.pop_back() {
                        break t;
                    }
                    q = self.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                }
            };
            // Eine Panik (kaputte Datei) darf den Arbeiter nicht beenden
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(false))).is_err() {
                log::error!("Bildanfrage abgebrochen (Panik)");
            }
        }
    }
}

static POOL: Pool = Pool::new(|| {
    let max = if lumenkorn_develop::low_memory() {
        4
    } else {
        8
    };
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, max)
});
/// Thumbnails und Vorschauen, die entwickelt werden müssen: Ein RAW belegt dabei
/// bis ~1,5 GB, im allgemeinen Pool wären es bis zu 8 gleichzeitig. Eigener Pool
/// statt einer Sperre, damit wartende Fotos fertige Vorschauen nicht aufhalten.
static DEVELOP_POOL: Pool = Pool::new(|| {
    if lumenkorn_develop::low_memory() {
        1
    } else {
        2
    }
});
// Speicher-Sparmodus: ein großes Bild nach dem anderen (ein RAW in voller
// Auflösung belegt beim Entwickeln bis ~1,5 GB). Gilt ab dem ersten Bild.
static FULL_POOL: Pool = Pool::new(|| {
    if lumenkorn_develop::low_memory() {
        1
    } else {
        2
    }
});
static TILE_POOL: Pool = Pool::new(|| 2);

/// Zuletzt gelieferte Bilder in voller Auflösung: (ID, Bearbeitung, JPEG).
/// Beim Vergleichen wird zwischen wenigen Bildern hin- und hergezoomt.
/// Schlüssel enthält Größe und Änderungszeit der Datei: Wird sie außerhalb
/// geändert, gilt das zwischengespeicherte Bild nicht mehr.
type FullKey = (i64, Option<(u64, std::time::SystemTime)>);
type FullEntry = (FullKey, Option<serde_json::Value>, Arc<Vec<u8>>);
/// Einträge und Zeitpunkt der letzten Nutzung (zum Freigeben, siehe `release_full`)
static FULL: Mutex<(Vec<FullEntry>, Option<Instant>)> = Mutex::new((Vec::new(), None));
const FULL_ENTRIES: usize = 6;

/// Gibt den Vollbild-Cache (bis 6 × ~10–100 MB) frei, wenn er `idle` lang
/// nicht benutzt wurde. `true`, wenn etwas freigegeben wurde.
pub fn release_full(idle: Duration) -> bool {
    let mut c = FULL.locked();
    if c.0.is_empty() || c.1.is_some_and(|t| t.elapsed() < idle) {
        return false;
    }
    *c = (Vec::new(), None);
    true
}

fn serve_full(state: &AppState, id: i64) -> Response<Vec<u8>> {
    let job = match state.catalog.locked().thumb_job(id) {
        Ok(j) => j,
        Err(_) => return status(StatusCode::NOT_FOUND),
    };
    let stamp = std::fs::metadata(&job.path)
        .ok()
        .and_then(|m| Some((m.len(), m.modified().ok()?)));
    let key = (id, stamp);
    let cached = {
        let mut c = FULL.locked();
        c.1 = Some(Instant::now());
        c.0.iter()
            .find(|(k, e, _)| *k == key && *e == job.edit)
            .map(|(_, _, bytes)| bytes.clone())
    };
    if let Some(bytes) = cached {
        // Kopie außerhalb der `FULL`-Sperre (kann bei 60-MP-Fotos 50–100 MB sein)
        return jpeg(bytes.to_vec());
    }
    // Unbearbeitetes JPEG: die Datei selbst (aus dem Seiten-Cache des
    // Systems) – nicht zusätzlich im Speicher halten.
    let cache = !thumbs::serves_original(&job);
    let t = Instant::now();
    match state.cache.render_full(&job) {
        Ok(bytes) => {
            log::info!("Volle Auflösung für Bild {id} in {:.2?}", t.elapsed());
            if !cache {
                let mut c = FULL.locked();
                c.0.retain(|(k, _, _)| k.0 != id);
                return jpeg(bytes);
            }
            // Für Cache und Antwort je ein Puffer – Kopie außerhalb der Sperre
            let bytes = Arc::new(bytes);
            {
                let mut c = FULL.locked();
                c.0.retain(|(k, _, _)| k.0 != id);
                c.0.insert(0, (key, job.edit.clone(), bytes.clone()));
                c.0.truncate(if lumenkorn_develop::low_memory() {
                    2
                } else {
                    FULL_ENTRIES
                });
            }
            jpeg(bytes.to_vec())
        }
        Err(e) => {
            log::warn!("Volle Auflösung {id}: {e}");
            status(StatusCode::UNPROCESSABLE_ENTITY)
        }
    }
}

fn serve(state: &AppState, path: &str) -> Served {
    let mut parts = path.trim_start_matches('/').split('/');
    let first = parts.next();
    if first == Some("face") {
        return Served::Now(
            match parts
                .next()
                .and_then(|s| s.parse::<i64>().ok())
                .and_then(|id| crate::people::face_thumb(state, id))
            {
                Some(b) => jpeg(b),
                None => status(StatusCode::NOT_FOUND),
            },
        );
    }
    if first == Some("tile") {
        let mut n = || -> Option<u32> { parts.next()?.trim_end_matches(".png").parse().ok() };
        let (z, x, y) = (n(), n(), n());
        return Served::Now(match (z, x, y) {
            (Some(z), Some(x), Some(y)) => match crate::geo::tile(state, z, x, y) {
                Some(b) => Response::builder()
                    .header(header::CONTENT_TYPE, "image/png")
                    .header(header::CACHE_CONTROL, "public, max-age=86400")
                    .body(b)
                    .unwrap(),
                None => status(StatusCode::NOT_FOUND),
            },
            _ => status(StatusCode::BAD_REQUEST),
        });
    }
    if first == Some("full") {
        return Served::Now(match parts.next().and_then(|s| s.parse::<i64>().ok()) {
            Some(id) => serve_full(state, id),
            None => status(StatusCode::BAD_REQUEST),
        });
    }
    let variant = match first {
        Some("thumb") => Variant::Thumb,
        Some("preview") => Variant::Preview,
        _ => return Served::Now(status(StatusCode::NOT_FOUND)),
    };
    let Some(id) = parts.next().and_then(|s| s.parse::<i64>().ok()) else {
        return Served::Now(status(StatusCode::BAD_REQUEST));
    };

    // Schnellweg: liegt im Cache
    if let Some(bytes) = state.cache.read(variant, id) {
        return Served::Now(jpeg(bytes));
    }

    let job = match state.catalog.locked().thumb_job(id) {
        Ok(j) => j,
        Err(_) => return Served::Now(status(StatusCode::NOT_FOUND)),
    };
    match state.cache.get_light(&state.catalog, variant, &job) {
        Ok(Some(bytes)) => Served::Now(jpeg(bytes)),
        Ok(None) => Served::Develop(variant, job),
        Err(e) => {
            log::warn!("Vorschau {id}: {e}");
            Served::Now(status(StatusCode::UNPROCESSABLE_ENTITY))
        }
    }
}

/// Vorschau, die entwickelt werden muss (siehe [`DEVELOP_POOL`])
fn serve_developed(
    state: &AppState,
    variant: Variant,
    job: &lumenkorn_core::catalog::ThumbJob,
) -> Response<Vec<u8>> {
    match state.cache.get_or_render(&state.catalog, variant, job) {
        Ok(bytes) => jpeg(bytes),
        Err(e) => {
            log::warn!("Vorschau {}: {e}", job.id);
            status(StatusCode::UNPROCESSABLE_ENTITY)
        }
    }
}

fn jpeg(bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, "image/jpeg")
        // Die URL enthält eine Version (?v=…), ändert sich also bei neuem Inhalt.
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(bytes)
        .unwrap()
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::is_app_origin;

    #[test]
    fn only_the_app_origins_get_cors() {
        // Windows/Android, macOS/Linux
        assert!(is_app_origin("http://tauri.localhost"));
        assert!(is_app_origin("https://tauri.localhost"));
        assert!(is_app_origin("tauri://localhost"));
        // Fremde Seiten und ähnlich aussehende Namen nicht
        assert!(!is_app_origin("null"));
        assert!(!is_app_origin("https://example.com"));
        assert!(!is_app_origin("http://tauri.localhost.example.com"));
        assert!(!is_app_origin("http://lw.localhost"));
        assert!(!is_app_origin("http://localhost:5179"));
        // Vite-Server aus `devUrl` nur im Entwicklungsbuild
        assert_eq!(
            is_app_origin("http://localhost:1420"),
            cfg!(debug_assertions)
        );
    }
}
