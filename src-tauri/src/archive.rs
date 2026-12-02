//! Ordner archivieren: Die Fotos eines Ordners (samt Unterordnern) werden durch
//! stark komprimierte Fassungen ersetzt, die Originale kommen in den Papierkorb
//! oder werden endgültig gelöscht. Bewertung, Schlagworte, Personen, Orte und
//! Bearbeitung bleiben, die Bearbeitung wirkt wie vorher und bleibt einstellbar.
//!
//! Was in die Datei kommt: `lumenkorn_develop::archive` (RAW und lineares EXR
//! als verlustbehaftetes DNG mit allem, was die Entwicklung aus dem RAW
//! braucht; JPEG neu komprimiert; PNG, TIFF, WebP als JPEG). Jede neue Fassung
//! wird geprüft, bevor sie das Original ersetzt; spart sie weniger als
//! [`MIN_SAVING`], bleibt das Original. Den Tausch von Datei und Katalog
//! übernimmt `lumenkorn_core::archive`. KI-Agenten haben keinen Zugang (kein
//! MCP-Werkzeug).
//!
//! Auf Wunsch entfernt es vorher doppelte Dateien im Ordner: Von Dateien mit
//! genau gleichem Inhalt bleibt die mit der meisten Arbeit daran
//! (`lumenkorn_core::dedup`), die anderen gehen wie abgelehnte Fotos samt
//! Katalogeintrag (`cull::delete_photos`); Bewertung, Markierung und
//! Schlagworte von Hand gehen auf das bleibende Foto über.

use crate::AppState;
use crate::worker::Job;
use lumenkorn_core::LockExt;
use lumenkorn_core::catalog::ArchiveCandidate;
use lumenkorn_core::formats::ImageKind;
use lumenkorn_core::{Error, archive, dedup};
use lumenkorn_develop::archive::{self as encode, ArchiveQuality, ArchiveSource};
use lumenkorn_develop::i18n::tr_s;
use lumenkorn_develop::tr;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State};

/// So viel muss eine neue Fassung mindestens sparen, sonst bleibt das Original
/// (ein schon kompaktes JPEG würde sonst nur schlechter)
const MIN_SAVING: f64 = 0.15;
/// Kantenlänge der Vorschau, die aus dem RAW ins Archiv-DNG übernommen wird
const PREVIEW_EDGE: u32 = 2560;
/// So viele doppelte Dateien zeigt der Dialog einzeln
const MAX_LISTED: usize = 200;

/// Was mit einem Foto geschieht
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// RAW (auch DNG) → Archiv-DNG
    Raw,
    /// Lineares EXR → Archiv-DNG
    Exr,
    /// JPEG neu komprimieren
    Jpeg,
    /// PNG, TIFF, WebP → JPEG
    Raster,
}

fn plan_for(c: &ArchiveCandidate) -> Option<Plan> {
    if c.kind == ImageKind::Raw {
        return Some(Plan::Raw);
    }
    match c.ext.to_ascii_lowercase().as_str() {
        "exr" => Some(Plan::Exr),
        "jpg" | "jpeg" | "jpe" | "jfif" => Some(Plan::Jpeg),
        "png" | "tif" | "tiff" | "webp" => Some(Plan::Raster),
        _ => None,
    }
}

/// Noch zu archivieren: vorhanden, nicht schon archiviert, Format bekannt
fn todo(c: &ArchiveCandidate) -> Option<Plan> {
    if c.missing || c.archived_from.is_some() {
        return None;
    }
    plan_for(c)
}

/// Vor dem Archivieren: was im Ordner liegt und was schon archiviert ist
#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveSummary {
    /// Fotos im Ordner samt Unterordnern (ohne fehlende)
    photos: usize,
    /// Was zu archivieren ist
    #[serde(flatten)]
    todo: Counts,
    /// Schon archiviert, Größe davor und jetzt
    archived: usize,
    archived_before: u64,
    archived_after: u64,
    trash_supported: bool,
    /// Doppelte Dateien, die wegfallen könnten (`None`: keine)
    duplicates: Option<DuplicateSummary>,
}

/// Zu archivierende Fotos: Anzahl je Art, Größe vorher und geschätzt danach
#[derive(Serialize, Debug, Default, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    raw: usize,
    jpeg: usize,
    other: usize,
    /// Größe der zu archivierenden Dateien
    bytes: u64,
    /// Geschätzte Größe danach, je Stufe
    estimate: Estimate,
}

/// Doppelte Dateien im Ordner laut Katalog (gleiche Größe, gleicher schneller
/// Hash); geprüft wird der ganze Inhalt erst beim Archivieren
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSummary {
    /// Dateien, die wegfielen, und ihre Größe
    count: usize,
    bytes: u64,
    /// Welche geht und welche bleibt (Pfade relativ zum Ordner), höchstens
    /// [`MAX_LISTED`]
    files: Vec<DuplicatePair>,
    /// Was ohne sie zu archivieren bliebe
    remaining: Counts,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct DuplicatePair {
    remove: String,
    keep: String,
}

/// Größe danach je Stufe (Byte); die Felder heißen wie [`ArchiveQuality`]
#[derive(Serialize, Debug, Default, PartialEq, Clone, Copy)]
pub struct Estimate {
    high: u64,
    balanced: u64,
    small: u64,
}

/// Byte je Pixel der neuen Fassung, gemessen an RAWs von sieben Kameras
/// (Median; je nach Kamera und Rauschen etwa 0,6- bis 1,5-mal so viel): das
/// Archiv-DNG bzw. ein Kamera-JPEG (Qualität 95), neu komprimiert. Für PNG,
/// TIFF und WebP gilt der JPEG-Wert.
fn bytes_per_pixel(plan: Plan, q: ArchiveQuality) -> f64 {
    let dng = matches!(plan, Plan::Raw | Plan::Exr);
    match (dng, q) {
        (true, ArchiveQuality::High) => 0.44,
        (true, ArchiveQuality::Balanced) => 0.29,
        (true, ArchiveQuality::Small) => 0.22,
        (false, ArchiveQuality::High) => 0.35,
        (false, ArchiveQuality::Balanced) => 0.18,
        (false, ArchiveQuality::Small) => 0.13,
    }
}

/// Geschätzte Größe einer Datei danach. Ohne Bildmaße gilt eine typische
/// Ausgangsgröße (RAW etwa 1,2, JPEG etwa 0,45 Byte je Pixel). Spart die neue
/// Fassung weniger als [`MIN_SAVING`], bleibt das Original – wie beim
/// Archivieren selbst.
fn estimate_file(plan: Plan, size: u64, dims: Option<(u64, u64)>, q: ArchiveQuality) -> u64 {
    let bpp = bytes_per_pixel(plan, q);
    let new = match dims {
        Some((w, h)) => (w * h) as f64 * bpp,
        None => {
            let typical = if matches!(plan, Plan::Raw | Plan::Exr) {
                1.2
            } else {
                0.45
            };
            size as f64 * bpp / typical
        }
    };
    if new > size as f64 * (1.0 - MIN_SAVING) {
        size
    } else {
        new.round() as u64
    }
}

fn summarize(candidates: &[ArchiveCandidate]) -> ArchiveSummary {
    let mut s = ArchiveSummary {
        trash_supported: crate::cull::trash_supported(),
        todo: counts(candidates.iter()),
        ..Default::default()
    };
    for c in candidates.iter().filter(|c| !c.missing) {
        s.photos += 1;
        if let Some(before) = c.archived_from {
            s.archived += 1;
            s.archived_before += before.max(0) as u64;
            s.archived_after += c.size.max(0) as u64;
        }
    }
    s
}

/// Zu archivierende Fotos unter `candidates` zählen und schätzen
fn counts<'a>(candidates: impl Iterator<Item = &'a ArchiveCandidate>) -> Counts {
    let mut s = Counts::default();
    for c in candidates {
        let Some(plan) = todo(c) else {
            continue;
        };
        match plan {
            Plan::Raw | Plan::Exr => s.raw += 1,
            Plan::Jpeg => s.jpeg += 1,
            Plan::Raster => s.other += 1,
        }
        let size = c.size.max(0) as u64;
        s.bytes += size;
        let dims = match (c.width, c.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some((w as u64, h as u64)),
            _ => None,
        };
        let est = |q| estimate_file(plan, size, dims, q);
        s.estimate.high += est(ArchiveQuality::High);
        s.estimate.balanced += est(ArchiveQuality::Balanced);
        s.estimate.small += est(ArchiveQuality::Small);
    }
    s
}

/// Was mit den doppelten Dateien unter `c` geschähe, nach dem Katalog
fn duplicate_plan(state: &AppState, c: &[ArchiveCandidate]) -> Result<Vec<dedup::Plan>, Error> {
    let ids: Vec<i64> = dedup::suspects(c)
        .into_iter()
        .flatten()
        .map(|i| c[i].id)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let info: HashMap<i64, _> = state
        .catalog
        .locked()
        .duplicate_info(&ids)?
        .into_iter()
        .map(|d| (d.id, d))
        .collect();
    Ok(dedup::plan(c, &info))
}

/// Übersicht der doppelten Dateien für den Dialog; `dir`: der Ordner
fn summarize_duplicates(
    dir: &str,
    c: &[ArchiveCandidate],
    plans: &[dedup::Plan],
) -> Option<DuplicateSummary> {
    let removed: HashSet<usize> = plans.iter().flat_map(|p| p.remove.clone()).collect();
    if removed.is_empty() {
        return None;
    }
    let rel = |p: &str| {
        Path::new(p)
            .strip_prefix(dir)
            .map_or_else(|_| p.to_string(), |r| r.to_string_lossy().into_owned())
    };
    Some(DuplicateSummary {
        count: removed.len(),
        bytes: removed.iter().map(|&i| c[i].size.max(0) as u64).sum(),
        files: plans
            .iter()
            .flat_map(|p| p.remove.iter().map(move |&r| (r, p.keep)))
            .take(MAX_LISTED)
            .map(|(r, k)| DuplicatePair {
                remove: rel(&c[r].path),
                keep: rel(&c[k].path),
            })
            .collect(),
        remaining: counts(
            c.iter()
                .enumerate()
                .filter(|(i, _)| !removed.contains(i))
                .map(|(_, x)| x),
        ),
    })
}

#[tauri::command(async)]
pub fn archive_summary(state: State<AppState>, path: String) -> Result<ArchiveSummary, Error> {
    let candidates = state.catalog.locked().archive_candidates(&path)?;
    let plans = duplicate_plan(&state, &candidates)?;
    let mut s = summarize(&candidates);
    s.duplicates = summarize_duplicates(&path, &candidates, &plans);
    Ok(s)
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct ArchiveProgress {
    done: usize,
    total: usize,
    current: Option<String>,
    failed: Vec<String>,
    /// Ersetzte Fotos
    archived: usize,
    /// Fotos, bei denen es sich nicht lohnte (bleiben, gelten als archiviert)
    kept: usize,
    /// Größe der ersetzten Fotos vorher und nachher
    before: u64,
    after: u64,
    /// Gerade werden doppelte Dateien geprüft (vor dem Archivieren);
    /// `done`/`total` zählen dann die geprüften Dateien
    checking: bool,
    /// Entfernte doppelte Dateien und ihre Größe
    duplicates: usize,
    duplicate_bytes: u64,
    finished: bool,
    cancelled: bool,
}

/// Archivieren und Übernahme ins Original, Wiederherstellen und Export schließen
/// einander aus (alle ersetzen bzw. schreiben Dateien in voller Auflösung).
fn claim_files(app: &AppHandle) -> Result<crate::task::Claim, Error> {
    crate::task::claim(app, |t| &t.export)
}

/// Archiviert die Fotos im Ordner `path` samt Unterordnern, im Hintergrund;
/// mit `remove_duplicates` werden vorher doppelte Dateien entfernt (wohin,
/// sagt `to_trash` wie bei den Originalen). Fortschritt per `archive-progress`.
#[tauri::command(async)]
pub fn archive_folder(
    app: AppHandle,
    path: String,
    quality: ArchiveQuality,
    to_trash: bool,
    remove_duplicates: bool,
) -> Result<(), Error> {
    if to_trash && !crate::cull::trash_supported() {
        return Err(Error::Invalid(
            tr_s(
                "Auf diesem System gibt es keinen Papierkorb.",
                "There is no trash on this system.",
            )
            .into(),
        ));
    }
    let all = app
        .state::<AppState>()
        .catalog
        .locked()
        .archive_candidates(&path)?;
    let plans = if remove_duplicates {
        duplicate_plan(&app.state::<AppState>(), &all)?
    } else {
        Vec::new()
    };
    claim_files(&app)?
        .full_res()?
        .spawn("archive", move |app, claim| {
            let state = app.state::<AppState>();
            let mut p = ArchiveProgress::default();
            let gone =
                remove_duplicates_of(app, &state, &all, &plans, to_trash, claim.task(), &mut p);
            let candidates: Vec<&ArchiveCandidate> = all
                .iter()
                .filter(|c| todo(c).is_some() && !gone.contains(&c.id))
                .collect();
            p.checking = false;
            p.done = 0;
            p.total = candidates.len();
            let mut changed = Vec::new();
            for (i, c) in candidates.iter().enumerate() {
                if claim.task().cancelled() {
                    p.cancelled = true;
                    break;
                }
                let name = Path::new(&c.path)
                    .file_name()
                    .map_or_else(|| c.path.clone(), |n| n.to_string_lossy().into_owned());
                p.done = i;
                p.current = Some(name.clone());
                let _ = app.emit("archive-progress", p.clone());
                match crate::task::catch_panic(|| archive_one(&state, c, quality, to_trash)) {
                    Ok(Outcome::Archived { before, after }) => {
                        p.archived += 1;
                        p.before += before;
                        p.after += after;
                        changed.push(c.id);
                    }
                    Ok(Outcome::Kept) => p.kept += 1,
                    Ok(Outcome::Skipped) => {}
                    Err(e) => {
                        log::warn!("Archivieren {}: {e}", c.path);
                        p.failed.push(format!("{name}: {e}"));
                        // Nach einem Fehler mitten im Tausch: sauberen Stand herstellen
                        archive::recover(&state.catalog, c.root_id, true);
                    }
                }
                // Speicher nach jedem RAW zurückgeben (bis ~1,5 GB je Foto)
                lumenkorn_develop::release_large_caches();
            }
            state.worker.submit(Job::Thumbs);
            log::info!(
                "Archiviert: {} von {} ersetzt, {} blieben, {} Fehler, {} → {} MB, {} doppelte Dateien entfernt ({} MB){}",
                p.archived,
                p.total,
                p.kept,
                p.failed.len(),
                p.before / 1_000_000,
                p.after / 1_000_000,
                p.duplicates,
                p.duplicate_bytes / 1_000_000,
                if p.cancelled { ", abgebrochen" } else { "" }
            );
            let _ = app.emit("catalog-updated", ());
            if !changed.is_empty() {
                let _ = app.emit("develop-external", serde_json::json!({ "ids": changed }));
            }
            // Wer „fertig“ meldet, gibt die Aufgabe vorher frei
            drop(claim);
            p.done = p.total;
            p.current = None;
            p.finished = true;
            let _ = app.emit("archive-progress", p);
        })
}

/// Doppelte Dateien entfernen, bevor archiviert wird: je Gruppe erst an den
/// Dateien prüfen (ganzer Inhalt, wirklich verschiedene Dateien), dann
/// Bewertung, Markierung und Schlagworte von Hand auf das bleibende Foto
/// übertragen und die Kopien samt Katalogeintrag entfernen. Liefert die IDs
/// der entfernten Fotos.
fn remove_duplicates_of(
    app: &AppHandle,
    state: &AppState,
    c: &[ArchiveCandidate],
    plans: &[dedup::Plan],
    to_trash: bool,
    task: &crate::task::Task,
    p: &mut ArchiveProgress,
) -> HashSet<i64> {
    let mut gone = HashSet::new();
    if plans.is_empty() {
        return gone;
    }
    let name = |path: &str| {
        Path::new(path)
            .file_name()
            .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
    };
    p.checking = true;
    p.total = plans.iter().map(|g| g.remove.len() + 1).sum();
    for plan in plans {
        if task.cancelled() {
            p.cancelled = true;
            break;
        }
        let keep = &c[plan.keep];
        p.current = Some(name(&keep.path));
        let _ = app.emit("archive-progress", p.clone());
        // Die bleibende Datei vorn (Index 0)
        let members: Vec<&ArchiveCandidate> = std::iter::once(keep)
            .chain(plan.remove.iter().map(|&i| &c[i]))
            .collect();
        let files: Vec<(&Path, i64)> = members
            .iter()
            .map(|m| (Path::new(m.path.as_str()), m.size))
            .collect();
        let groups = dedup::identical(&files, task.cancel_flag());
        p.done += members.len();
        // Nur, was wirklich dasselbe ist wie die bleibende Datei
        let Some(same) = groups.into_iter().find(|g| g.contains(&0)) else {
            continue;
        };
        let copies: Vec<&ArchiveCandidate> = same
            .into_iter()
            .filter(|&j| j != 0)
            .map(|j| members[j])
            .collect();
        let ids: Vec<i64> = copies.iter().map(|m| m.id).collect();
        if let Err(e) = state.catalog.locked().merge_duplicates(keep.id, &ids) {
            log::warn!("Doppelte Dateien von {}: {e}", keep.path);
            p.failed.push(format!("{}: {e}", name(&keep.path)));
            continue;
        }
        let files: Vec<(i64, String, i64)> = copies
            .iter()
            .map(|m| (m.id, m.path.clone(), m.size))
            .collect();
        match crate::cull::delete_photos(state, &files, to_trash) {
            Ok(r) => {
                log::info!(
                    "{} bleibt, {} gleiche Datei(en) entfernt",
                    keep.path,
                    r.deleted.len()
                );
                p.duplicates += r.deleted.len();
                p.duplicate_bytes += r.bytes.max(0) as u64;
                gone.extend(r.deleted);
                for f in r.failed {
                    p.failed.push(format!("{}: {}", name(&f.path), f.error));
                }
            }
            Err(e) => {
                log::warn!("Doppelte Dateien von {}: {e}", keep.path);
                p.failed.push(format!("{}: {e}", name(&keep.path)));
            }
        }
    }
    gone
}

/// Bricht das Archivieren vor dem nächsten Foto ab.
#[tauri::command]
pub fn archive_cancel(state: State<AppState>) {
    state.tasks.export.cancel();
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Outcome {
    Archived {
        before: u64,
        after: u64,
    },
    /// Lohnte nicht; bleibt, gilt als archiviert
    Kept,
    /// Eignet sich nicht (Transparenz, CMYK-JPEG …); bleibt unverändert
    Skipped,
}

/// Ein Foto archivieren
fn archive_one(
    state: &AppState,
    c: &ArchiveCandidate,
    quality: ArchiveQuality,
    to_trash: bool,
) -> Result<Outcome, String> {
    let Some(plan) = todo(c) else {
        return Ok(Outcome::Skipped);
    };
    let photo = Path::new(&c.path);
    let size = std::fs::metadata(photo)
        .map_err(|e| tr!("Datei nicht lesbar: {e}", "File not readable: {e}"))?
        .len();
    // Seit dem letzten Abgleich von außen geändert: Der Katalog kennt die Datei
    // nicht so, wie sie ist
    if size as i64 != c.size {
        return Err(tr_s(
            "Die Datei wurde verändert – bitte den Ordner neu einlesen.",
            "The file has changed – please rescan the folder.",
        )
        .into());
    }
    let e = |e: lumenkorn_develop::Error| e.to_string();
    let meta = || {
        let cat = state.catalog.locked();
        let mut meta = cat
            .export_meta(c.id)
            .inspect_err(|err| log::warn!("Metadaten für {}: {err}", c.id))
            .unwrap_or_default();
        meta.gps = cat.location(c.id).ok().flatten().map(|l| (l.lat, l.lon));
        meta
    };
    let raw_change = archive::Change {
        ext: "dng".into(),
        kind: ImageKind::Raw,
        orientation: None,
    };
    // Neue Fassung erzeugen (ohne Katalogsperre)
    let (data, change, check) = match plan {
        Plan::Raw => {
            if encode::is_archive_file(photo) {
                return keep(state, c);
            }
            let src = ArchiveSource::from_raw(photo).map_err(e)?;
            let preview = lumenkorn_core::thumbs::embedded_preview(photo, PREVIEW_EDGE);
            let fp = src.fingerprint();
            let data = src
                .encode(preview.as_ref(), quality.dng(), Some(&meta()))
                .map_err(e)?;
            (data, raw_change, Check::Dng(Box::new(fp)))
        }
        Plan::Exr => {
            let Some(src) = ArchiveSource::from_exr(photo).map_err(e)? else {
                return Ok(Outcome::Skipped);
            };
            let fp = src.fingerprint();
            let data = src.encode(None, quality.dng(), Some(&meta())).map_err(e)?;
            (data, raw_change, Check::Dng(Box::new(fp)))
        }
        Plan::Jpeg => {
            let dims = lumenkorn_develop::raster::dimensions(photo).map_err(|e| e.to_string())?;
            let Some(data) = encode::recompress_jpeg(photo, quality.jpeg()).map_err(e)? else {
                return Ok(Outcome::Skipped);
            };
            let change = archive::Change {
                ext: c.ext.clone(),
                kind: ImageKind::Raster,
                orientation: None,
            };
            (data, change, Check::Size(dims))
        }
        Plan::Raster => {
            let o = c.orientation.unwrap_or(1).clamp(1, 8) as u16;
            let (w, h) = lumenkorn_develop::raster::dimensions(photo).map_err(|e| e.to_string())?;
            let Some(data) =
                encode::raster_to_jpeg(photo, o, quality.jpeg(), Some(&meta())).map_err(e)?
            else {
                return Ok(Outcome::Skipped);
            };
            let change = archive::Change {
                ext: "jpg".into(),
                kind: ImageKind::Raster,
                // Aufgerichtet gespeichert
                orientation: Some(1),
            };
            let dims = if (5..=8).contains(&o) { (h, w) } else { (w, h) };
            (data, change, Check::Size(dims))
        }
    };
    if data.len() as f64 > size as f64 * (1.0 - MIN_SAVING) {
        return keep(state, c);
    }
    // Ziel: gleicher Name oder neue Endung, nie eine vergebene Datei
    let target = archive::target_path(photo, &change.ext, |p| {
        std::fs::symlink_metadata(p).is_ok()
            || state
                .catalog
                .locked()
                .library_paths(&[p.to_string_lossy().into_owned()])
                .map_or(true, |s| !s.is_empty())
    })
    .ok_or_else(|| {
        tr!(
            "Kein freier Name für {}",
            "No free name for {}",
            photo.display()
        )
    })?;
    let staging = archive::staging_path(&target);
    let written = write_durable(&staging, &data);
    let after = data.len() as u64;
    drop(data);
    if let Err(err) = written.and_then(|()| check.verify(&staging)) {
        let _ = std::fs::remove_file(&staging);
        return Err(err);
    }
    // Datei und Katalog gehören zusammen: Das Beenden wartet
    let _critical = crate::exit::critical();
    archive::commit(
        &state.catalog,
        c,
        &staging,
        &target,
        &change,
        to_trash,
        &crate::cull::remove,
    )?;
    state.cache.remove(c.id);
    state.develop.forget(c.id);
    Ok(Outcome::Archived {
        before: size,
        after,
    })
}

/// Lohnt nicht: Original bleibt, gilt als archiviert
fn keep(state: &AppState, c: &ArchiveCandidate) -> Result<Outcome, String> {
    state
        .catalog
        .locked()
        .archive_mark_unchanged(c)
        .map_err(|e| e.to_string())?;
    Ok(Outcome::Kept)
}

/// Prüfung der neuen Fassung, bevor sie das Original ersetzt
enum Check {
    /// Archiv-DNG: wie Lumenkorn es lädt, mit dem Ausgangsbild vergleichen
    Dng(Box<encode::Fingerprint>),
    /// JPEG: lesbar, mit diesen Maßen
    Size((u32, u32)),
}

impl Check {
    fn verify(&self, file: &Path) -> Result<(), String> {
        match self {
            Check::Dng(fp) => encode::verify(file, fp).map_err(|e| e.to_string()),
            Check::Size(want) => {
                let got = lumenkorn_develop::raster::dimensions(file).map_err(|e| e.to_string())?;
                if got != *want {
                    return Err(tr!(
                        "Neue Fassung hat {}×{} statt {}×{} Pixel",
                        "New version has {}×{} instead of {}×{} pixels",
                        got.0,
                        got.1,
                        want.0,
                        want.1
                    ));
                }
                // Ganz dekodieren: Ein Fehler in den Bilddaten zeigt sich erst hier
                lumenkorn_develop::raster::open(file)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        }
    }
}

/// Zwischendatei schreiben und auf die Platte bringen, bevor das Original geht
fn write_durable(path: &Path, data: &[u8]) -> Result<(), String> {
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(path)?;
        f.write_all(data)?;
        f.sync_all()
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(path);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(path: &str, kind: ImageKind, ext: &str) -> ArchiveCandidate {
        ArchiveCandidate {
            id: 1,
            root_id: 1,
            path: path.into(),
            kind,
            ext: ext.into(),
            size: 100,
            mtime: 0,
            quick_hash: String::new(),
            orientation: None,
            width: None,
            height: None,
            missing: false,
            archived_from: None,
        }
    }

    #[test]
    fn plans_by_type() {
        assert_eq!(todo(&cand("a.CR3", ImageKind::Raw, "cr3")), Some(Plan::Raw));
        assert_eq!(todo(&cand("a.dng", ImageKind::Raw, "dng")), Some(Plan::Raw));
        assert_eq!(
            todo(&cand("a.exr", ImageKind::Raster, "exr")),
            Some(Plan::Exr)
        );
        assert_eq!(
            todo(&cand("a.JPG", ImageKind::Raster, "JPG")),
            Some(Plan::Jpeg)
        );
        assert_eq!(
            todo(&cand("a.tif", ImageKind::Raster, "tif")),
            Some(Plan::Raster)
        );
        assert_eq!(
            todo(&cand("a.webp", ImageKind::Raster, "webp")),
            Some(Plan::Raster)
        );
        let mut done = cand("a.jpg", ImageKind::Raster, "jpg");
        done.archived_from = Some(500);
        assert_eq!(todo(&done), None);
        let mut gone = cand("a.jpg", ImageKind::Raster, "jpg");
        gone.missing = true;
        assert_eq!(todo(&gone), None);
    }

    #[test]
    fn summary_counts_what_is_left() {
        let mut archived = cand("d.dng", ImageKind::Raw, "dng");
        archived.archived_from = Some(1000);
        archived.size = 250;
        let mut missing = cand("e.jpg", ImageKind::Raster, "jpg");
        missing.missing = true;
        let s = summarize(&[
            cand("a.cr3", ImageKind::Raw, "cr3"),
            cand("b.jpg", ImageKind::Raster, "jpg"),
            cand("c.png", ImageKind::Raster, "png"),
            archived,
            missing,
        ]);
        assert_eq!(
            (
                s.photos,
                s.todo.raw,
                s.todo.jpeg,
                s.todo.other,
                s.todo.bytes
            ),
            (4, 1, 1, 1, 300)
        );
        assert_eq!(
            (s.archived, s.archived_before, s.archived_after),
            (1, 1000, 250)
        );
    }

    #[test]
    fn estimate_depends_on_the_level() {
        let q = [
            ArchiveQuality::High,
            ArchiveQuality::Balanced,
            ArchiveQuality::Small,
        ];
        // 24-MP-RAW, 30 MB: stärkere Kompression, kleinere Datei
        let raw: Vec<u64> = q
            .iter()
            .map(|&q| estimate_file(Plan::Raw, 30_000_000, Some((6000, 4000)), q))
            .collect();
        assert_eq!(raw, [10_560_000, 6_960_000, 5_280_000]);
        // Schon kompaktes JPEG (2 MB, 12 MP): nur „stark“ spart genug, sonst bleibt es
        let jpeg: Vec<u64> = q
            .iter()
            .map(|&q| estimate_file(Plan::Jpeg, 2_000_000, Some((4000, 3000)), q))
            .collect();
        assert_eq!(jpeg, [2_000_000, 2_000_000, 1_560_000]);
        // Ohne Maße: Anteil an der Dateigröße
        assert_eq!(
            estimate_file(Plan::Raw, 12_000_000, None, ArchiveQuality::Balanced),
            2_900_000
        );

        let mut big = cand("a.cr3", ImageKind::Raw, "cr3");
        (big.size, big.width, big.height) = (30_000_000, Some(6000), Some(4000));
        let s = summarize(&[big]).todo;
        assert!(s.estimate.high > s.estimate.balanced && s.estimate.balanced > s.estimate.small);
        assert!(s.estimate.high < s.bytes);
    }

    #[test]
    fn durable_write_leaves_nothing_on_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("x.tmp");
        write_durable(&p, b"abc").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"abc");
        assert!(write_durable(&tmp.path().join("fehlt").join("x.tmp"), b"abc").is_err());
    }

    /// Der Dialog zeigt, was geht und was bleibt, und zählt ohne die Kopien
    #[test]
    fn duplicate_summary_lists_and_recounts() {
        let dir = Path::new("ordner");
        // Pfade wie im Katalog: mit dem Trenner der Plattform
        let path = |n: &str| {
            n.split('/')
                .fold(dir.to_path_buf(), |p, c| p.join(c))
                .to_string_lossy()
                .into_owned()
        };
        let mut a = cand(&path("a.jpg"), ImageKind::Raster, "jpg");
        let mut b = cand(&path("sub/a.jpg"), ImageKind::Raster, "jpg");
        let mut raw = cand(&path("x.cr3"), ImageKind::Raw, "cr3");
        (a.id, b.id, raw.id) = (1, 2, 3);
        let c = [a, b, raw];
        let plans = [dedup::Plan {
            keep: 0,
            remove: vec![1],
        }];
        let s = summarize_duplicates(&dir.to_string_lossy(), &c, &plans).unwrap();
        assert_eq!((s.count, s.bytes), (1, 100));
        assert_eq!(
            s.files,
            vec![DuplicatePair {
                remove: Path::new("sub")
                    .join("a.jpg")
                    .to_string_lossy()
                    .into_owned(),
                keep: "a.jpg".into(),
            }]
        );
        assert_eq!(
            (s.remaining.raw, s.remaining.jpeg, s.remaining.bytes),
            (1, 1, 200)
        );
        assert_eq!(summarize(&c).todo.jpeg, 2);
        assert!(summarize_duplicates("ordner", &c, &[]).is_none());
    }
}
