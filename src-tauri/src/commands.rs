//! Befehle, die das Frontend per `invoke` aufruft.

use crate::AppState;
use crate::worker::Job;
use lumenkorn_core::LockExt;
use lumenkorn_core::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

type CmdResult<T> = std::result::Result<T, Error>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    platform: &'static str,
    data_dir: String,
    /// Gesetzt, wenn der Katalog von einer neueren Version stammt (Meldung)
    catalog_too_new: Option<String>,
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    use tauri::Manager;
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        data_dir: app
            .try_state::<AppState>()
            .map(|s| s.data_dir.display().to_string())
            .unwrap_or_default(),
        catalog_too_new: app.try_state::<crate::CatalogTooNew>().map(|c| c.0.clone()),
    }
}

/// Beendet die App (Hinweis „Katalog von neuerer Version“).
#[tauri::command]
pub fn app_exit(app: tauri::AppHandle) {
    app.exit(0);
}

/// Öffnet eine Webadresse im Standardbrowser (Dialog „Über Lumenkorn“:
/// Quelltext, Lizenzen). Nur https-Adressen ohne Leer- und Steuerzeichen.
#[tauri::command]
pub fn open_url(url: String) -> CmdResult<()> {
    let ok = url.starts_with("https://")
        && url.len() < 1024
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"');
    if !ok {
        return Err(Error::Invalid(url));
    }
    launch_browser(&url)?;
    Ok(())
}

/// Startet den Standardbrowser. Die Adresse muss der Aufrufer geprüft haben
/// (nur http/https, keine Leer- und Steuerzeichen).
pub(crate) fn launch_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(url).spawn()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(url).spawn()?;
    Ok(())
}

/// Sprache für Meldungen aus dem Hintergrund (Fehler, Hinweise): „de“ oder „en“.
/// Wird gemerkt, damit schon Meldungen beim nächsten Start (Absturzhinweis,
/// Grafikkarte) in dieser Sprache entstehen.
#[tauri::command]
pub fn set_language(state: State<AppState>, lang: String) {
    let en = lang == "en";
    lumenkorn_develop::i18n::set_english(en);
    if let Err(e) = lumenkorn_develop::fsutil::write_atomic(
        &crate::language_file(&state.data_dir),
        if en { b"en" } else { b"de" },
    ) {
        log::warn!("Sprache nicht gespeichert: {e}");
    }
}

// --- Quellordner -----------------------------------------------------------

#[tauri::command(async)]
pub fn list_roots(state: State<AppState>) -> CmdResult<Vec<Root>> {
    state.catalog.locked().roots()
}

#[tauri::command]
pub async fn add_root(app: tauri::AppHandle, path: String) -> CmdResult<Root> {
    crate::blocking(app, move |state| {
        // Prüfen ohne Katalogsperre: Ein schlafendes Netzlaufwerk braucht Sekunden
        let norm = Catalog::prepare_root(&PathBuf::from(path))?;
        let root = state.catalog.locked().add_root_normalized(&norm)?;
        if let Some(w) = state.watcher.locked().as_mut()
            && let Err(e) = w.watch(Path::new(&root.path))
        {
            log::warn!("Kann {} nicht überwachen: {e}", root.path);
        }
        state.worker.submit(Job::Scan(root.id));
        Ok(root)
    })
    .await
}

/// Entfernt den Ordner nur aus dem Katalog – Dateien bleiben unangetastet.
#[tauri::command]
pub async fn remove_root(app: tauri::AppHandle, id: i64) -> CmdResult<()> {
    crate::blocking(app, move |state| {
        let root = state.catalog.locked().root(id)?;
        // Gesicherte Originale: Ihre Ordner verlieren die Markierung, damit die
        // Dateien beim erneuten Hinzufügen als Fotos erscheinen statt unsichtbar zu
        // bleiben (der Katalogeintrag, der auf sie verweist, geht gleich verloren)
        let original_dirs: std::collections::BTreeSet<PathBuf> = state
            .catalog
            .locked()
            .saved_originals_of_root(id)?
            .into_iter()
            .filter_map(|s| Path::new(&s.backup).parent().map(Path::to_path_buf))
            .collect();
        // In Portionen, die Katalogsperre ist dazwischen frei: Ein Ordner mit
        // Zehntausenden Fotos legt die Oberfläche sonst lange still
        lumenkorn_core::catalog::Catalog::remove_root_chunked(&state.catalog, id)?;
        crate::ai::forget_in_index(state, None);
        if let Some(w) = state.watcher.locked().as_mut() {
            w.unwatch(Path::new(&root.path));
        }
        for d in &original_dirs {
            lumenkorn_core::scanner::unmark_original_dir(d);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn rescan_root(state: State<AppState>, id: i64) {
    state.worker.submit(Job::Rescan(id));
}

/// Ordner mit eigener Einstellung „Unterordner einbeziehen“ (Pfad, an/aus)
#[tauri::command(async)]
pub fn folder_options(state: State<AppState>) -> CmdResult<Vec<(String, bool)>> {
    state.catalog.locked().folder_options()
}

/// „Unterordner einbeziehen“ für einen Ordner setzen und seinen Quellordner
/// neu abgleichen: Ausgeschlossene Fotos verschwinden aus der Bibliothek
/// (Bewertungen und Bearbeitungen bleiben im Katalog), einbezogene kommen
/// zurück.
#[tauri::command(async)]
pub fn folder_set_subfolders(state: State<AppState>, path: String, include: bool) -> CmdResult<()> {
    let norm = lumenkorn_core::paths::normalize_dir(std::path::Path::new(&path));
    let root = {
        let cat = state.catalog.locked();
        cat.set_folder_subfolders_normalized(&norm, include)?;
        crate::settings::apply_folder_rules(&state.data_dir, &cat);
        cat.roots()?
            .into_iter()
            .filter(|r| lumenkorn_core::paths::is_within(&norm, &r.path))
            .max_by_key(|r| r.path.len())
    };
    if let Some(r) = root {
        state.worker.submit(Job::Rescan(r.id));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn folder_tree(state: State<AppState>, root_id: i64) -> CmdResult<FolderNode> {
    state.catalog.locked().folder_tree(root_id)
}

// --- Bilder -----------------------------------------------------------------

#[tauri::command]
pub async fn query_images(
    app: tauri::AppHandle,
    query: ImageQuery,
) -> CmdResult<Vec<ImageSummary>> {
    crate::blocking(app, move |state| {
        state.catalog.locked().query_images(&query)
    })
    .await
}

/// Statistik der Fotos einer Ansicht (gleiche Filter wie die Liste)
#[tauri::command]
pub async fn photo_stats(
    app: tauri::AppHandle,
    query: ImageQuery,
) -> CmdResult<lumenkorn_core::stats::PhotoStats> {
    // Viele volle Abfragen hintereinander: über eine eigene Leseverbindung im
    // Blocking-Pool, damit weder Katalogsperre noch Tokio-Worker blockieren
    crate::blocking(app, move |state| {
        crate::read_catalog(state, |c| c.photo_stats(&query))
    })
    .await
}

/// Vorhandene Dateitypen einer Ansicht (für den Dateityp-Filter)
#[tauri::command(async)]
pub fn file_types(
    state: State<AppState>,
    query: ImageQuery,
) -> CmdResult<Vec<lumenkorn_core::stats::FileTypeCount>> {
    state.catalog.locked().file_types(&query)
}

#[tauri::command(async)]
pub fn image_detail(state: State<AppState>, id: i64) -> CmdResult<ImageDetail> {
    state.catalog.locked().image(id)
}

#[tauri::command]
pub async fn set_rating(app: tauri::AppHandle, ids: Vec<i64>, rating: i64) -> CmdResult<()> {
    crate::blocking(app, move |state| {
        state.catalog.locked().set_rating(&ids, rating)?;
        crate::cull_assist::note_decisions(&ids);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn set_flag(app: tauri::AppHandle, ids: Vec<i64>, flag: i64) -> CmdResult<()> {
    crate::blocking(app, move |state| {
        state.catalog.locked().set_flag(&ids, flag)?;
        crate::cull_assist::note_decisions(&ids);
        Ok(())
    })
    .await
}

#[tauri::command(async)]
pub fn add_tag(state: State<AppState>, image_id: i64, name: String) -> CmdResult<Vec<ImageTag>> {
    let cat = state.catalog.locked();
    cat.add_tag(image_id, &name, TagSource::Manual, None)?;
    cat.image_tags(image_id)
}

#[tauri::command(async)]
pub fn remove_tag(state: State<AppState>, image_id: i64, name: String) -> CmdResult<Vec<ImageTag>> {
    let cat = state.catalog.locked();
    cat.remove_tag(image_id, &name)?;
    cat.image_tags(image_id)
}

// --- Projekte ---------------------------------------------------------------

#[tauri::command(async)]
pub fn list_projects(state: State<AppState>) -> CmdResult<Vec<Project>> {
    state.catalog.locked().projects()
}

#[tauri::command(async)]
pub fn create_project(
    state: State<AppState>,
    name: String,
    description: String,
) -> CmdResult<Project> {
    state.catalog.locked().create_project(&name, &description)
}

#[tauri::command(async)]
pub fn update_project(
    state: State<AppState>,
    id: i64,
    name: String,
    description: String,
) -> CmdResult<Project> {
    state
        .catalog
        .locked()
        .update_project(id, &name, &description)
}

#[tauri::command(async)]
pub fn delete_project(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.docs.delete_project(id);
    state.catalog.locked().delete_project(id)
}

#[tauri::command(async)]
pub fn add_project_folder(
    state: State<AppState>,
    project_id: i64,
    path: String,
    recursive: bool,
) -> CmdResult<Project> {
    let norm = lumenkorn_core::paths::normalize_dir(Path::new(&path));
    state
        .catalog
        .locked()
        .add_project_folder_normalized(project_id, &norm, recursive)
}

#[tauri::command(async)]
pub fn remove_project_folder(
    state: State<AppState>,
    project_id: i64,
    path: String,
) -> CmdResult<Project> {
    state
        .catalog
        .locked()
        .remove_project_folder(project_id, &path)
}
