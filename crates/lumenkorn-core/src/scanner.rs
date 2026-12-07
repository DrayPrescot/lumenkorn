//! Ordner-Scan: gleicht die Dateien auf der Platte mit dem Katalog ab.
//!
//! Es wird nichts importiert oder kopiert. Neue Dateien werden aufgenommen,
//! geänderte neu eingelesen, verschobene/umbenannte per Inhalts-Hash
//! wiedererkannt (Bearbeitungen bleiben erhalten) und verschwundene als
//! „fehlend“ markiert statt gelöscht. Erst nach [`MISSING_GRACE`] nimmt
//! [`forget_vanished`] sie ganz aus dem Katalog.

use crate::LockExt;
use crate::catalog::{Catalog, KnownImage, NewImage};
use crate::error::{Error, Result};
use crate::formats::{self, ImageKind};
use crate::metadata;
use crate::model::{ScanPhase, ScanProgress, ScanReport};
use lumenkorn_develop::{i18n::tr_s, tr};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;
use walkdir::{DirEntry, WalkDir};

/// Ordner, die nie Fotos des Nutzers enthalten.
const SKIP_DIRS: &[&str] = &[
    "@eaDir",
    "$RECYCLE.BIN",
    "System Volume Information",
    "node_modules",
    "#recycle",
];

struct FoundFile {
    path: PathBuf,
    ext: String,
    kind: ImageKind,
    size: i64,
    mtime: i64,
}

enum Action {
    /// Neue Datei (evtl. verschoben – wird anhand des Hashes entschieden).
    New,
    /// Bekannte Datei mit geändertem Inhalt.
    Changed(i64),
}

/// Eigene Ordner der App (Daten, Thumbnail-Cache): nie katalogisieren. Unter
/// Windows liegen sie in `%LOCALAPPDATA%` und sind nicht am Namen als
/// versteckt erkennbar – ein Quellordner wie `C:\Users\X` würde sonst die
/// eigenen Thumbnails als Fotos aufnehmen (und für jedes wieder eines erzeugen).
static EXCLUDED: std::sync::RwLock<Vec<PathBuf>> = std::sync::RwLock::new(Vec::new());

pub fn set_excluded_dirs(dirs: Vec<PathBuf>) {
    *EXCLUDED.write().unwrap_or_else(|e| e.into_inner()) = dirs;
}

/// Unterordner in die Bibliothek aufnehmen? Ein Standard (Einstellungen) und
/// Abweichungen je Ordner (Rechtsklick im Ordnerbaum). Die Einstellung eines
/// Ordners gilt für seine Unterordner, nicht für seine eigenen Fotos: Ein
/// Ordner gehört dazu, wenn alle Ordner über ihm bis zum Quellordner ihre
/// Unterordner einbeziehen.
struct SubfolderRules {
    default: bool,
    /// Ordnerpfad (Schlüssel aus [`rule_key`]) → einbeziehen
    folders: HashMap<String, bool>,
}

static SUBFOLDERS: std::sync::LazyLock<std::sync::RwLock<SubfolderRules>> =
    std::sync::LazyLock::new(|| {
        std::sync::RwLock::new(SubfolderRules {
            default: true,
            folders: HashMap::new(),
        })
    });

/// Vergleichbarer Schlüssel eines Ordnerpfads (ohne abschließenden Trenner,
/// unter Windows ohne Groß-/Kleinschreibung)
fn rule_key(p: &str) -> String {
    let s = p.trim_end_matches(['/', '\\']);
    if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s.to_string()
    }
}

/// Regeln setzen: `default` für Ordner ohne eigene Einstellung, `folders`
/// je Ordner (Pfad, einbeziehen).
pub fn set_subfolder_rules(default: bool, folders: &[(String, bool)]) {
    *SUBFOLDERS.write().unwrap_or_else(|e| e.into_inner()) = SubfolderRules {
        default,
        folders: folders.iter().map(|(p, v)| (rule_key(p), *v)).collect(),
    };
}

/// Nimmt `dir` seine Unterordner in die Bibliothek auf?
pub fn includes_subfolders(dir: &Path) -> bool {
    let r = SUBFOLDERS.read().unwrap_or_else(|e| e.into_inner());
    r.folders
        .get(&rule_key(&dir.to_string_lossy()))
        .copied()
        .unwrap_or(r.default)
}

/// Liegt der Ordner `dir` (unter `root`) außerhalb der Bibliothek, weil ein
/// Ordner über ihm seine Unterordner nicht einbezieht?
fn hidden_by_rules(root: &Path, dir: &Path) -> bool {
    dir.ancestors()
        .skip(1)
        .take_while(|a| a.starts_with(root))
        .any(|a| !includes_subfolders(a))
}

pub fn is_excluded(p: &Path) -> bool {
    EXCLUDED
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|d| p.starts_with(d))
}

/// Markierung in Export-Ordnern, die Lumenkorn selbst angelegt hat. Solche
/// Ordner werden nicht katalogisiert – sonst tauchte jedes exportierte Foto als
/// neues Foto in der Bibliothek auf (wie in Lightroom landen Exporte nicht im
/// Katalog).
pub const EXPORT_MARKER: &str = ".lumenkorn-export";

/// Standard-Unterordner für den Export, relativ zum Ordner des Fotos
pub const DEFAULT_EXPORT_SUBFOLDER: &str = "Export";

/// Prüft den relativen Export-Unterordner aus den Einstellungen und liefert
/// ihn bereinigt (`/` als Trenner). Erlaubt sind mehrere Ebenen
/// (`Export/JPEG`), `..` (`../Exporte`) und `.` (neben dem Original); leer
/// heißt Standard. Absolute Pfade und unter Windows ungültige Namen nicht.
pub fn check_export_subfolder(rel: &str) -> std::result::Result<String, String> {
    let rel = rel.trim();
    if rel.is_empty() {
        return Ok(DEFAULT_EXPORT_SUBFOLDER.into());
    }
    let norm = rel.replace('\\', "/");
    // Nur Trenner („/“): derselbe Ordner wie das Original
    if norm.trim_matches('/').is_empty() {
        return Ok(".".into());
    }
    if norm.starts_with('/') || norm.contains(':') {
        return Err(tr!(
            "„{rel}“ ist kein relativer Pfad",
            "“{rel}” is not a relative path"
        ));
    }
    let parts: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
    for p in &parts {
        if matches!(*p, "." | "..") {
            continue;
        }
        let stem = p.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit());
        let bad = p.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c))
            || p.ends_with('.')
            || p.ends_with(' ')
            || reserved;
        if bad {
            return Err(tr!(
                "„{p}“ ist als Ordnername nicht erlaubt",
                "“{p}” is not allowed as a folder name"
            ));
        }
    }
    Ok(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}

/// Exportordner für ein Foto, ohne ihn anzulegen: `rel` (siehe
/// [`check_export_subfolder`]) relativ zum Ordner des Fotos, `..` aufgelöst.
pub fn export_dir_path(photo: &Path, rel: &str) -> Option<PathBuf> {
    let mut dir = photo.parent()?.to_path_buf();
    for p in rel.split('/').filter(|p| !p.is_empty()) {
        match p {
            "." => {}
            ".." => {
                // Nicht über die Wurzel des Laufwerks hinaus
                if dir.parent().is_some() {
                    dir.pop();
                }
            }
            p => dir.push(p),
        }
    }
    Some(dir)
}

/// Standard-Exportziel: Unterordner `rel` neben dem Foto (Einstellungen,
/// sonst „Export“). Legt ihn an, falls nötig, und markiert ihn dann als
/// Export-Ordner. Ein schon vorhandener Ordner bleibt unmarkiert (er kann
/// eigene Fotos enthalten).
pub fn export_dir_for(photo: &Path, rel: &str) -> std::io::Result<PathBuf> {
    let dir = export_dir_path(photo, rel)
        .ok_or_else(|| std::io::Error::other(tr_s("Foto ohne Ordner", "Photo without folder")))?;
    if !dir.is_dir() {
        std::fs::create_dir_all(&dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.attributes(0x2); // FILE_ATTRIBUTE_HIDDEN
        }
        use std::io::Write;
        opts.open(dir.join(EXPORT_MARKER))?.write_all(
            b"Von Lumenkorn angelegter Export-Ordner. Diese Datei loeschen, damit Lumenkorn die Fotos hier aufnimmt.\n",
        )?;
    }
    Ok(dir)
}

fn is_export_dir(dir: &Path) -> bool {
    dir.join(EXPORT_MARKER).is_file()
}

/// Markierung im Ordner mit gesicherten Originalen („Bearbeitung ins Original
/// übernehmen“). Wie Export-Ordner wird er nicht katalogisiert: Das Foto steht
/// schon mit seiner neuen Fassung in der Bibliothek.
pub const ORIGINAL_MARKER: &str = ".lumenkorn-original";

/// Name des Ordners mit gesicherten Originalen neben dem Foto
pub const ORIGINAL_DIR: &str = "Original";

/// Ordner mit gesicherten Originalen (trägt die Markierung)?
pub fn is_original_dir(dir: &Path) -> bool {
    dir.join(ORIGINAL_MARKER).is_file()
}

/// Markierung entfernen: Die Originale darin werden wieder ganz normale Fotos.
/// Für einen Quellordner, der aus der Bibliothek genommen wird – sonst lägen sie
/// beim erneuten Hinzufügen unsichtbar im Ordner „Original“.
pub fn unmark_original_dir(dir: &Path) {
    if is_original_dir(dir)
        && let Err(e) = std::fs::remove_file(dir.join(ORIGINAL_MARKER))
    {
        log::warn!("Markierung in {} nicht entfernt: {e}", dir.display());
    }
}

/// Endung der Zwischendatei beim Übernehmen ins Original
const BAKE_STAGING: &str = ".lumenkorn-neu-";

/// Zwischendatei, in die die neue Fassung von `photo` geschrieben wird, bevor
/// ein Umbenennen das Foto ersetzt. Enthält den Namen des Fotos (man sieht,
/// wozu sie gehört) und die Prozessnummer; keine Bildendung, der Scan nimmt sie
/// also nie auf.
pub fn bake_staging_path(photo: &Path) -> PathBuf {
    let mut name = photo.as_os_str().to_owned();
    name.push(format!("{BAKE_STAGING}{}.tmp", std::process::id()));
    PathBuf::from(name)
}

/// Zwischendatei eines abgebrochenen Übernehmens (anderer Prozess) entfernen.
/// Sie lässt sich jederzeit neu erzeugen; Foto und Original sind unberührt.
fn remove_bake_leftover(path: &Path) {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let Some(pid) = name
        .strip_suffix(".tmp")
        .and_then(|n| n.rsplit_once(BAKE_STAGING))
        .map(|(_, pid)| pid)
    else {
        return;
    };
    if pid.parse::<u32>().is_ok_and(|p| p != std::process::id()) {
        match std::fs::remove_file(path) {
            Ok(()) => log::info!(
                "Reste eines abgebrochenen Übernehmens entfernt: {}",
                path.display()
            ),
            Err(e) => log::warn!("{} nicht entfernt: {e}", path.display()),
        }
    }
}

/// Ordner für das gesicherte Original von `photo`: `Original` neben dem Foto,
/// angelegt und markiert, falls nötig. Gibt es dort schon einen eigenen
/// Ordner „Original“ ohne Markierung (mit Fotos aus der Bibliothek), wird er
/// nicht angetastet, sondern `Original-2` usw. genommen.
pub fn original_dir_for(photo: &Path) -> std::io::Result<PathBuf> {
    let parent = photo
        .parent()
        .ok_or_else(|| std::io::Error::other(tr_s("Foto ohne Ordner", "Photo without folder")))?;
    for n in 1..1000 {
        let dir = if n == 1 {
            parent.join(ORIGINAL_DIR)
        } else {
            parent.join(format!("{ORIGINAL_DIR}-{n}"))
        };
        if dir.is_dir() {
            if is_original_dir(&dir) {
                return Ok(dir);
            }
            continue;
        }
        if dir.exists() {
            continue; // eine Datei dieses Namens
        }
        std::fs::create_dir(&dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.attributes(0x2); // FILE_ATTRIBUTE_HIDDEN
        }
        use std::io::Write;
        opts.open(dir.join(ORIGINAL_MARKER))?.write_all(
            b"Von Lumenkorn angelegt: Originale von Fotos, deren Bearbeitung uebernommen wurde. Lumenkorn nimmt diese Dateien nicht in die Bibliothek auf.\n",
        )?;
        return Ok(dir);
    }
    Err(std::io::Error::other(tr_s(
        "Kein freier Ordnername für das Original",
        "No free folder name for the original",
    )))
}

/// Ordner mit gesicherten Originalen entfernen, wenn außer der Markierung
/// nichts mehr darin liegt
pub fn remove_original_dir_if_empty(dir: &Path) {
    if !is_original_dir(dir) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let only_marker = rd
        .flatten()
        .all(|e| e.file_name().to_string_lossy() == ORIGINAL_MARKER);
    if only_marker {
        let _ = std::fs::remove_file(dir.join(ORIGINAL_MARKER));
        let _ = std::fs::remove_dir(dir);
    }
}

/// Von Lumenkorn angelegte Export-Ordner unter `dir`: im ganzen Baum bzw.
/// (`recursive = false`) nur direkt darunter, wo der Export sie neben den
/// Fotos anlegt. Versteckte Ordner werden übersprungen.
pub fn export_dirs_in(dir: &Path, recursive: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut it = WalkDir::new(dir)
        .follow_links(false)
        .min_depth(1)
        .max_depth(if recursive { usize::MAX } else { 1 })
        .into_iter();
    while let Some(entry) = it.next() {
        let Ok(e) = entry else { continue };
        if !e.file_type().is_dir() {
            continue;
        }
        if e.file_name().to_string_lossy().starts_with('.') {
            it.skip_current_dir();
        } else if is_export_dir(e.path()) {
            out.push(e.path().to_path_buf());
            it.skip_current_dir();
        }
    }
    out
}

fn is_skipped(e: &DirEntry) -> bool {
    if e.depth() == 0 {
        return false;
    }
    let name = e.file_name().to_string_lossy();
    name.starts_with('.')
        || (e.file_type().is_dir()
            && (SKIP_DIRS.contains(&name.as_ref())
                || is_excluded(e.path())
                || is_export_dir(e.path())
                || is_original_dir(e.path())
                // Der Ordner darüber bezieht seine Unterordner nicht ein (die
                // Ebenen darüber hat der Durchlauf schon geprüft)
                || e.path().parent().is_some_and(|p| !includes_subfolders(p))))
}

/// Quellordner nicht erreichbar (Laufwerk abgesteckt, NAS schläft)? Dann
/// nichts abgleichen – sonst gälten alle Fotos darin als fehlend.
fn ensure_online(root: &Path) -> Result<()> {
    if root.is_dir() {
        Ok(())
    } else {
        Err(Error::NotFound(tr!(
            "Quellordner nicht erreichbar: {} (Laufwerk getrennt?)",
            "Source folder not reachable: {} (drive disconnected?)",
            root.display()
        )))
    }
}

/// Findet ein Scan keine Datei, obwohl mehr als so viele Fotos bekannt sind,
/// gilt der Ordner als nicht bereit statt als leer.
const EMPTY_ROOT_GUARD: usize = 20;

pub(crate) fn mtime_secs(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Scannt einen Quellordner vollständig.
///
/// Die Datenbank wird nur kurz gesperrt; Dateisystemzugriffe und EXIF-Lesen
/// laufen parallel ohne Sperre, damit die Oberfläche bedienbar bleibt.
pub fn scan_root(
    catalog: &Mutex<Catalog>,
    root_id: i64,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> Result<ScanReport> {
    let root = catalog.locked().root(root_id)?;
    ensure_online(Path::new(&root.path))?;
    // Abgebrochenes Archivieren zuerst abschließen oder zurücknehmen (die
    // Zwischendateien räumt `walk` sonst weg)
    crate::archive::recover(catalog, root_id, false);
    let known = catalog.locked().known_images(root_id)?;
    let mut w = Walked::default();
    walk(Path::new(&root.path), &mut w, &|n| {
        progress(ScanProgress {
            root_id,
            phase: ScanPhase::Walking,
            done: n,
            total: 0,
        })
    });
    // Ein Quellordner, der plötzlich leer wirkt (Netzlaufwerk antwortet mit
    // einer leeren Liste), darf nicht alle Fotos als fehlend markieren
    let present = known.iter().filter(|k| !k.missing).count();
    if w.files.is_empty() && present > EMPTY_ROOT_GUARD {
        log::warn!(
            "Scan von {} abgebrochen: keine Dateien gefunden, aber {present} Fotos bekannt",
            root.path
        );
        return Err(Error::NotFound(tr!(
            "Im Quellordner {} wurden keine Fotos gefunden, obwohl {} bekannt sind. Der Abgleich wurde abgebrochen (Laufwerk nicht bereit?).",
            "No photos were found in source folder {}, although {} are known. The scan was cancelled (drive not ready?).",
            root.path,
            present
        )));
    }
    let mut known = known;
    w.keep_readable(&mut known);
    let mut report = reconcile(catalog, root_id, w.files, known, progress)?;
    // Alle Ordner auf der Platte merken – auch leere oder solche mit nur
    // nicht unterstützten Dateien erscheinen so im Ordnerbaum
    let dirs: Vec<String> = w
        .dirs
        .iter()
        .map(|d| d.to_string_lossy().into_owned())
        .collect();
    report.folders_changed = catalog.locked().set_folders(root_id, &dirs)?;
    report.unsupported = w.unsupported.into_iter().collect();
    report.unreadable = w.unreadable;
    Ok(report)
}

/// Gleicht nur die gemeldeten Pfade ab statt den ganzen Quellordner.
///
/// Für die Dateiüberwachung: Eine neue Datei in einem Ordner mit 50 000
/// Fotos kostet so einen Dateizugriff statt 50 000. Gemeldet werden können
/// Dateien und Ordner, auch solche, die es nicht mehr gibt (gelöscht,
/// umbenannt). Ein vorhandener Ordner wird samt Inhalt abgeglichen, für
/// einen verschwundenen werden alle Bilder darin als fehlend markiert –
/// außer sie tauchen im selben Durchgang an anderer Stelle wieder auf
/// (verschoben, per Inhalts-Hash erkannt).
pub fn scan_paths(
    catalog: &Mutex<Catalog>,
    root_id: i64,
    changed: &[PathBuf],
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> Result<ScanReport> {
    let root = catalog.locked().root(root_id)?;
    let root_path = Path::new(&root.path);
    ensure_online(root_path)?;
    crate::archive::recover(catalog, root_id, false);
    // Nur Pfade in diesem Quellordner, keine versteckten oder übersprungenen
    let mut changed: Vec<PathBuf> = changed
        .iter()
        .filter_map(|p| within_root(root_path, p))
        .filter(|p| !in_skipped_dir(root_path, p))
        .collect();
    changed.sort();
    changed.dedup();
    // Pfade unterhalb eines ebenfalls gemeldeten Ordners werden mit ihm
    // erfasst. Sortiert folgen Unterpfade direkt auf ihren Ordner.
    let mut tops: Vec<&PathBuf> = Vec::new();
    for p in &changed {
        if tops.last().is_none_or(|t| !p.starts_with(t)) {
            tops.push(p);
        }
    }

    let mut w = Walked::default();
    // Gemeldete Ordner, die es nicht mehr gibt (gelöscht, umbenannt)
    let mut gone: Vec<String> = Vec::new();
    for p in &tops {
        match std::fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() => {
                if p.as_path() != root_path {
                    w.dirs.push(p.to_path_buf());
                }
                walk(p, &mut w, &|_| {});
            }
            Ok(m) if m.is_file() => {
                if let Some(f) = found_file(p.to_path_buf(), &m) {
                    w.files.push(f);
                } else if let Some(ext) = formats::unsupported_image(p) {
                    *w.unsupported.entry(ext).or_default() += 1;
                }
            }
            // Gelöscht oder umbenannt: bekannte Bilder und Ordner darunter betroffen
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                gone.push(p.to_string_lossy().into_owned())
            }
            // Anderer Fehler (Zugriff, Netz): weder gelöscht noch abgleichen
            Err(_) => w.failed.push(p.to_path_buf()),
            _ => {}
        }
    }
    let found = std::mem::take(&mut w.files);
    let top_strings: Vec<String> = tops
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let known = catalog.locked().known_images_under(root_id, &top_strings)?;

    // Betroffen sind die bekannten Bilder, die selbst oder deren Ordner (auf
    // irgendeiner Ebene) gemeldet wurden – per Nachschlagen statt jeden
    // Pfad mit jedem gemeldeten Ordner zu vergleichen.
    let reported: HashSet<&Path> = tops.iter().map(|p| p.as_path()).collect();
    // Dazu alle bereits fehlenden: Taucht eins hier wieder auf (zurück-
    // kopiert, Ordner zurückverschoben), wird es per Inhalts-Hash
    // wiedererkannt statt doppelt angelegt. Erneut als fehlend gezählt
    // werden sie nicht.
    let affected: Vec<KnownImage> = known
        .into_iter()
        .filter(|k| {
            k.missing
                || Path::new(&k.path)
                    .ancestors()
                    .take_while(|a| a.starts_with(root_path))
                    .any(|a| reported.contains(a))
        })
        .collect();
    let mut affected = affected;
    w.keep_readable(&mut affected);
    let mut report = reconcile(catalog, root_id, found, affected, progress)?;
    let dirs: Vec<String> = w
        .dirs
        .iter()
        .map(|d| d.to_string_lossy().into_owned())
        .collect();
    report.folders_changed = catalog.locked().update_folders(root_id, &dirs, &gone)?;
    report.unsupported = w.unsupported.into_iter().collect();
    report.unreadable = w.unreadable;
    Ok(report)
}

/// So lange bleibt ein Foto, dessen Datei verschwunden ist (von außen gelöscht
/// oder aus der Bibliothek verschoben), ausgeblendet im Katalog. Taucht die
/// Datei in dieser Zeit wieder auf (aus dem Papierkorb zurückgeholt,
/// zurückverschoben), sind Bewertung, Bearbeitung, Schlagworte und Gesichter
/// noch da. Danach nimmt [`forget_vanished`] es ganz heraus.
pub const MISSING_GRACE: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 3600);

/// Was [`forget_vanished`] aus dem Katalog genommen hat
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Forgotten {
    pub images: Vec<i64>,
    /// Gesichter dieser Fotos (ihre Ausschnitte kann der Aufrufer löschen)
    pub faces: Vec<i64>,
}

/// Nimmt Fotos aus dem Katalog, deren Datei seit mehr als `grace` fehlt –
/// samt Bearbeitungen, Schlagworten und Gesichtern. Dateien auf der Platte
/// bleiben unberührt.
///
/// Vorher wird am Dateisystem geprüft, dass die Datei noch fehlt und ihr
/// Quellordner erreichbar ist: Ohne angesteckte Platte gilt ein Foto als
/// fehlend, solange es nur nicht zu sehen ist. Liegt die Datei wieder da, bleibt
/// das Foto; der nächste Abgleich nimmt es wieder auf. Die Katalogsperre gilt
/// nur für die Abfragen, nicht für die Dateizugriffe.
pub fn forget_vanished(catalog: &Mutex<Catalog>, grace: std::time::Duration) -> Result<Forgotten> {
    let cutoff = crate::catalog::now() - grace.as_secs() as i64;
    let candidates = catalog.locked().vanished_before(cutoff)?;
    if candidates.is_empty() {
        return Ok(Forgotten::default());
    }
    let mut online: HashMap<String, bool> = HashMap::new();
    let gone: HashSet<i64> = candidates
        .into_iter()
        .filter(|(_, path, root)| {
            *online
                .entry(root.clone())
                .or_insert_with(|| Path::new(root).is_dir())
                && std::fs::symlink_metadata(path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        })
        .map(|(id, _, _)| id)
        .collect();
    if gone.is_empty() {
        return Ok(Forgotten::default());
    }
    let mut cat = catalog.locked();
    // Nur, was noch immer fehlt: Ein Abgleich während der Prüfung kann ein Foto
    // wieder aufgenommen haben
    let images: Vec<i64> = cat
        .vanished_before(cutoff)?
        .into_iter()
        .map(|(id, _, _)| id)
        .filter(|id| gone.contains(id))
        .collect();
    let faces = cat.forget_images(&images)?;
    Ok(Forgotten { images, faces })
}

/// Ein gemeldeter Pfad in der Schreibweise des Quellordners, falls er darin
/// liegt. Der Quellordner ist normiert (`canonicalize`); gemeldete Pfade können
/// anders geschrieben sein – unter Windows etwa mit Kurznamen („RUNNER~1“) oder
/// über eine Verknüpfung. Dann wird der tiefste noch vorhandene Ordner normiert
/// und der Rest (z. B. eine gelöschte Datei) wieder angehängt.
fn within_root(root: &Path, p: &Path) -> Option<PathBuf> {
    if p.starts_with(root) {
        // Neu zusammensetzen: einheitliche Trennzeichen (unter Windows „\“
        // statt gemischt mit „/“), sonst passt der Pfad nicht zum Katalog
        return Some(p.components().collect());
    }
    let mut base = p;
    let mut rest = Vec::new();
    loop {
        if std::fs::canonicalize(base).is_ok() {
            let mut full = PathBuf::from(crate::paths::normalize_dir(base));
            full.extend(rest.iter().rev());
            return full.starts_with(root).then_some(full);
        }
        rest.push(base.file_name()?);
        base = base.parent()?;
    }
}

/// Liegt `p` in einem Ordner, den der Scan überspringt (versteckt, System,
/// durch „Unterordner einbeziehen“ ausgeschlossen)?
fn in_skipped_dir(root: &Path, p: &Path) -> bool {
    // Datei: entscheidend ist ihr Ordner; Ordner: er selbst
    let dir = if p.is_file() || formats::classify(p).is_some() {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    is_excluded(p)
        || hidden_by_rules(root, dir)
        || p.strip_prefix(root).is_ok_and(|rel| {
            rel.components().any(|c| {
                let n = c.as_os_str().to_string_lossy();
                n.starts_with('.') || SKIP_DIRS.contains(&n.as_ref())
            })
        })
        // Export-Ordner und gesicherte Originale (auch der gemeldete Ordner selbst)
        || p
            .ancestors()
            .take_while(|a| *a != root && a.starts_with(root))
            .any(|a| is_export_dir(a) || is_original_dir(a))
}

fn found_file(path: PathBuf, meta: &std::fs::Metadata) -> Option<FoundFile> {
    let (ext, kind) = formats::classify(&path)?;
    Some(FoundFile {
        path,
        ext,
        kind,
        size: meta.len() as i64,
        mtime: mtime_secs(meta),
    })
}

/// Ergebnis eines Durchlaufs durch einen Ordner.
#[derive(Default)]
struct Walked {
    files: Vec<FoundFile>,
    /// Unterordner (ohne den Startordner)
    dirs: Vec<PathBuf>,
    /// Bilder in nicht unterstützten Formaten, je Endung
    unsupported: std::collections::BTreeMap<String, usize>,
    /// Nicht lesbare Einträge (z. B. fehlende Berechtigung)
    unreadable: usize,
    /// Pfade, an denen das Lesen scheiterte. Bekannte Bilder darunter gelten
    /// nicht als fehlend – ein kurz nicht antwortender NAS-Ordner soll nicht
    /// Tausende Fotos ausblenden.
    failed: Vec<PathBuf>,
}

impl Walked {
    /// Bekannte Bilder unter nicht lesbaren Pfaden nicht abgleichen
    fn keep_readable(&self, known: &mut Vec<KnownImage>) {
        if !self.failed.is_empty() {
            known.retain(|k| {
                !self
                    .failed
                    .iter()
                    .any(|f| Path::new(&k.path).starts_with(f))
            });
        }
    }
}

/// Neue Dateien, deren Inhalt es in einem anderen Quellordner gab und dort nicht
/// mehr gibt: Sie wurden verschoben, Bewertung und Bearbeitung ziehen mit um. Sonst
/// entstünde ein neues, leeres Foto und das alte bliebe für immer als fehlend zurück.
/// Das Dateisystem wird ohne Katalogsperre befragt.
fn moved_from_elsewhere(
    catalog: &Mutex<Catalog>,
    root_id: i64,
    read: &[(NewImage, Action)],
    vanished: &HashMap<(&str, i64), Vec<i64>>,
) -> Result<HashMap<(String, i64), Vec<i64>>> {
    let mut out: HashMap<(String, i64), Vec<i64>> = HashMap::new();
    let wanted: Vec<(&str, i64)> = read
        .iter()
        .filter(|(_, action)| matches!(action, Action::New))
        .map(|(img, _)| (img.quick_hash.as_str(), img.size))
        .filter(|key| !vanished.contains_key(key))
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    if wanted.is_empty() || catalog.locked().roots()?.len() < 2 {
        return Ok(out);
    }
    for chunk in wanted.chunks(500) {
        let found: Vec<_> = {
            let cat = catalog.locked();
            chunk
                .iter()
                .map(|(hash, size)| cat.images_elsewhere(root_id, hash, *size))
                .collect::<Result<_>>()?
        };
        for ((hash, size), rows) in chunk.iter().zip(found) {
            for (id, path, root) in rows {
                // Quellordner nicht erreichbar (Platte ab): Dann ist das Foto nur
                // nicht zu sehen, und dies hier ist eine Kopie
                if Path::new(&root).is_dir() && !Path::new(&path).exists() {
                    out.entry(((*hash).to_string(), *size))
                        .or_default()
                        .push(id);
                }
            }
        }
    }
    Ok(out)
}

/// Sammelt alle Bilddateien und Unterordner unter `dir` ein.
fn walk(dir: &Path, out: &mut Walked, progress: &dyn Fn(usize)) {
    for entry in WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            // Nach einem Absturz beim Umbenennen: Die Datei kommt zurück und wird
            // über die Dateiüberwachung oder den nächsten Scan wieder aufgenommen
            if e.file_type().is_file() {
                crate::rename::recover_leftover(e.path());
                remove_bake_leftover(e.path());
            }
            !is_skipped(e)
        })
    {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                log::warn!("Überspringe: {err}");
                out.unreadable += 1;
                // Nicht vorhanden ist kein Lesefehler (gelöschte Datei)
                let gone = err
                    .io_error()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound);
                if let (Some(p), false) = (err.path(), gone) {
                    out.failed.push(p.to_path_buf());
                }
                continue;
            }
        };
        if entry.file_type().is_dir() {
            if entry.depth() > 0 {
                out.dirs.push(entry.into_path());
            }
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let path = entry.into_path();
        if let Some(f) = found_file(path.clone(), &meta) {
            out.files.push(f);
            if out.files.len().is_multiple_of(500) {
                progress(out.files.len());
            }
        } else if let Some(ext) = formats::unsupported_image(&path) {
            *out.unsupported.entry(ext).or_default() += 1;
        }
    }
}

/// Gleicht gefundene Dateien mit bekannten Bildern ab und schreibt das
/// Ergebnis. `known` sind genau die Bilder, die der Durchgang abdeckt: Was
/// davon nicht gefunden wurde, gilt als verschoben oder fehlend.
fn reconcile(
    catalog: &Mutex<Catalog>,
    root_id: i64,
    found: Vec<FoundFile>,
    known: Vec<KnownImage>,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> Result<ScanReport> {
    let report_progress = |phase, done, total| {
        progress(ScanProgress {
            root_id,
            phase,
            done,
            total,
        })
    };

    // Dateien, die das Archivieren gerade tauscht, kommen nicht vor: weder als
    // neu (das Original kurz vor dem Entfernen) noch als fehlend oder geändert
    let busy = catalog.locked().archive_busy_paths(root_id)?;
    let (found, known): (Vec<FoundFile>, Vec<KnownImage>) = if busy.is_empty() {
        (found, known)
    } else {
        (
            found
                .into_iter()
                .filter(|f| !busy.contains(f.path.to_string_lossy().as_ref()))
                .collect(),
            known
                .into_iter()
                .filter(|k| !busy.contains(&k.path))
                .collect(),
        )
    };

    // 1. Mit dem Katalog abgleichen
    let by_path: HashMap<&str, &KnownImage> = known.iter().map(|k| (k.path.as_str(), k)).collect();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut unchanged_but_missing = Vec::new();
    let mut to_read: Vec<(FoundFile, Action)> = Vec::new();
    let mut report = ScanReport {
        root_id,
        ..Default::default()
    };

    for f in found {
        let key = f.path.to_string_lossy();
        match by_path.get(key.as_ref()) {
            Some(k) => {
                seen.insert(k.id);
                if k.size == f.size && k.mtime == f.mtime {
                    report.unchanged += 1;
                    if k.missing {
                        unchanged_but_missing.push(k.id);
                    }
                } else {
                    to_read.push((f, Action::Changed(k.id)));
                }
            }
            None => to_read.push((f, Action::New)),
        }
    }

    // 2. Hash und Metadaten parallel lesen
    let total = to_read.len();
    let done = AtomicUsize::new(0);
    let read: Vec<(NewImage, Action)> = to_read
        .into_par_iter()
        .filter_map(|(f, action)| {
            let hash = match metadata::quick_hash(&f.path) {
                Ok(h) => h,
                Err(err) => {
                    log::warn!("{}: {err}", f.path.display());
                    return None;
                }
            };
            // Ein Absturz im EXIF-/RAW-Leser darf nicht den ganzen Scan beenden
            let meta =
                std::panic::catch_unwind(|| metadata::read(&f.path, f.kind)).unwrap_or_else(|_| {
                    log::warn!("{}: Metadaten nicht lesbar (Absturz)", f.path.display());
                    Default::default()
                });
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(50) || n == total {
                report_progress(ScanPhase::Reading, n, total);
            }
            Some((to_new_image(root_id, &f, hash, meta), action))
        })
        .collect();

    // Nicht mehr gefundene Bilder sind Kandidaten für „verschoben“.
    let mut vanished: HashMap<(&str, i64), Vec<i64>> = HashMap::new();
    for k in known.iter().filter(|k| !seen.contains(&k.id)) {
        vanished
            .entry((k.quick_hash.as_str(), k.size))
            .or_default()
            .push(k.id);
    }

    let mut elsewhere = moved_from_elsewhere(catalog, root_id, &read, &vanished)?;

    // 3. Schreiben – in Portionen zu je 1000 Fotos, jede in einer Transaktion.
    // Dazwischen wird die Katalogsperre freigegeben: Der erste Import von
    // 50 000 Fotos (jedes mit Suchindex-Eintrag) hielte die Oberfläche sonst
    // für die ganze Dauer an.
    if !read.is_empty() {
        report_progress(ScanPhase::Writing, 0, read.len());
    }
    let mut written = 0;
    for (k, chunk) in read.chunks(1000).enumerate() {
        let mut cat = catalog.locked();
        cat.with_tx(|tx| {
            if k == 0 {
                for id in &unchanged_but_missing {
                    Catalog::set_missing(tx, *id, false)?;
                }
            }
            for (img, action) in chunk {
                match action {
                    Action::Changed(id) => {
                        Catalog::update_image_content(tx, *id, img)?;
                        report.updated += 1;
                    }
                    // Ein paralleler Scan (z. B. nach dem Zusammenfügen und
                    // zugleich die Ordnerüberwachung) hat den Pfad schon
                    // eingetragen: nur aktualisieren. Ein zweites Einfügen
                    // scheiterte am eindeutigen Pfad und verwürfe die Portion.
                    Action::New if let Some(id) = Catalog::image_id_by_path(tx, &img.path)? => {
                        Catalog::update_image_content(tx, id, img)?;
                    }
                    Action::New => {
                        let moved_from = vanished
                            .get_mut(&(img.quick_hash.as_str(), img.size))
                            .and_then(|ids| ids.pop())
                            .or_else(|| {
                                elsewhere
                                    .get_mut(&(img.quick_hash.clone(), img.size))
                                    .and_then(|ids| ids.pop())
                            });
                        // Den alten Eintrag gibt es nicht mehr (`forget_vanished`
                        // lief dazwischen): als neues Foto aufnehmen
                        match moved_from {
                            Some(id) if Catalog::move_image(tx, id, img)? => {
                                report.moved += 1;
                            }
                            _ => {
                                Catalog::insert_image(tx, img)?;
                                report.added += 1;
                            }
                        }
                    }
                }
            }
            Ok(())
        })?;
        drop(cat);
        written += chunk.len();
        if read.len() > 1000 {
            report_progress(ScanPhase::Writing, written, read.len());
        }
    }
    let mut cat = catalog.locked();
    cat.with_tx(|tx| {
        if read.is_empty() {
            for id in &unchanged_but_missing {
                Catalog::set_missing(tx, *id, false)?;
            }
        }
        let known_missing: HashSet<i64> =
            known.iter().filter(|k| k.missing).map(|k| k.id).collect();
        for id in vanished.values().flatten() {
            if !known_missing.contains(id) {
                Catalog::set_missing(tx, *id, true)?;
                report.missing += 1;
            }
        }
        Catalog::mark_scanned(tx, root_id)?;
        Ok(())
    })?;

    Ok(report)
}

fn to_new_image(
    root_id: i64,
    f: &FoundFile,
    quick_hash: String,
    meta: metadata::Metadata,
) -> NewImage {
    let path = f.path.to_string_lossy().into_owned();
    let dir = f
        .path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_name = f
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    NewImage {
        root_id,
        path,
        dir,
        file_name,
        ext: f.ext.clone(),
        kind: f.kind,
        size: f.size,
        mtime: f.mtime,
        quick_hash,
        meta,
    }
}
