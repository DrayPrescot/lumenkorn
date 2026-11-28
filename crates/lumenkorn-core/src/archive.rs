//! Archivieren im Dateisystem: Die Datei eines Fotos gegen ihre komprimierte
//! Fassung tauschen, ohne dass das Foto je fehlt, verloren geht oder doppelt im
//! Katalog landet, und nach einem Absturz aufräumen. Was in die Datei kommt,
//! entscheiden `lumenkorn_develop::archive` und `src-tauri/src/archive.rs`.
//!
//! Ablauf je Foto ([`commit`]): Die neue Fassung liegt schon geprüft in einer
//! Zwischendatei, die der Scan nie aufnimmt. Dann wird der Tausch im Katalog
//! eingetragen (`archived.pending`, das Foto zeigt auf die neue Datei), erst
//! danach werden die Dateien bewegt, zuletzt ist der Tausch fertig. Solange er
//! läuft, lässt der Scan beide Pfade aus. Bricht das Programm mittendrin ab,
//! stellt [`recover`] vor dem nächsten Scan einen sauberen Stand her – im
//! Zweifel den alten: Das Original wird erst entfernt, wenn die neue Datei an
//! ihrem Platz liegt.

use crate::LockExt;
use crate::catalog::{ArchiveCandidate, ArchiveSwap, Catalog, PendingArchive};
use crate::formats::ImageKind;
use lumenkorn_develop::tr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Entfernt das Original: in den Papierkorb (`true`) oder endgültig. Kommt aus
/// der App, die den Papierkorb kennt.
pub type Remove<'a> = &'a dyn Fn(&Path, bool) -> Result<(), String>;

/// Wohin die komprimierte Fassung von `photo` mit der Endung `ext` kommt:
/// derselbe Pfad, wenn die Endung bleibt (Groß-/Kleinschreibung wie gehabt),
/// sonst gleicher Name mit neuer Endung, bei Belegung `Name-2.ext` usw.
/// `taken` sagt, ob ein Pfad schon vergeben ist (Platte oder Katalog).
pub fn target_path(photo: &Path, ext: &str, taken: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let old_ext = photo.extension()?.to_string_lossy();
    if same_type(&old_ext, ext) {
        return Some(photo.to_path_buf());
    }
    let dir = photo.parent()?;
    let stem = photo.file_stem()?.to_string_lossy();
    (1..=999).find_map(|n| {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let p = dir.join(name);
        (!taken(&p)).then_some(p)
    })
}

/// Gleiche Endung (ohne Groß-/Kleinschreibung, „jpeg“ = „jpg“)
fn same_type(a: &str, b: &str) -> bool {
    let norm = |e: &str| {
        let e = e.to_ascii_lowercase();
        match e.as_str() {
            "jpeg" | "jpe" | "jfif" => "jpg".to_string(),
            "tiff" => "tif".to_string(),
            _ => e,
        }
    };
    norm(a) == norm(b)
}

/// Zwischendatei für die komprimierte Fassung, die nach `target` soll. Keine
/// Bildendung (der Scan nimmt sie nie auf), Reste eines anderen Prozesses räumt
/// der Scan weg.
pub fn staging_path(target: &Path) -> PathBuf {
    crate::scanner::bake_staging_path(target)
}

/// Was sich am Foto ändert, wenn es archiviert ist
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub ext: String,
    pub kind: ImageKind,
    /// Neue EXIF-Lage, wenn die neue Datei aufgerichtet ist
    pub orientation: Option<i64>,
}

/// Tauscht die Datei des Fotos `c` gegen `staging` (die geprüfte neue Fassung)
/// unter dem Pfad `target` und entfernt das Original mit `remove`. Bei einem
/// Fehler ist alles wie vorher, die Zwischendatei ist weg. Liefert die Größe
/// der neuen Datei.
pub fn commit(
    catalog: &Mutex<Catalog>,
    c: &ArchiveCandidate,
    staging: &Path,
    target: &Path,
    change: &Change,
    to_trash: bool,
    remove: Remove,
) -> Result<u64, String> {
    let photo = Path::new(&c.path);
    let discard = || {
        let _ = std::fs::remove_file(staging);
    };
    let same = target == photo;
    if !same && std::fs::symlink_metadata(target).is_ok() {
        discard();
        return Err(tr!(
            "{} gibt es schon",
            "{} already exists",
            target.display()
        ));
    }
    let swap = match swap_for(staging, target, change, to_trash) {
        Ok(s) => s,
        Err(e) => {
            discard();
            return Err(e);
        }
    };
    // Begleitdateien „foto.cr3.xmp“ ziehen mit; vorher suchen, solange es das
    // Foto noch gibt
    let sidecars = if same {
        Vec::new()
    } else {
        crate::rename::sidecars_of(&[photo])
    };
    if let Err(e) = catalog.locked().archive_begin(c, &swap) {
        discard();
        return Err(e.to_string());
    }
    let revert = |why: String| -> Result<u64, String> {
        if let Err(e) = catalog.locked().archive_revert(c.id) {
            log::error!("Archivieren von {} nicht zurückgenommen: {e}", c.path);
        }
        Err(why)
    };
    if same {
        // In den Papierkorb erst das Original, dann die neue Fassung an seinen
        // Platz; endgültig ersetzt ein Umbenennen die Datei auf einmal
        if to_trash && let Err(e) = remove(photo, true) {
            discard();
            return revert(tr!(
                "Original nicht in den Papierkorb verschoben: {e}",
                "Original not moved to the trash: {e}"
            ));
        }
        if let Err(e) = std::fs::rename(staging, photo) {
            if to_trash {
                // Das Original liegt im Papierkorb, die neue Fassung bleibt als
                // Zwischendatei: Der Tausch bleibt eingetragen, `recover` legt sie
                // beim nächsten Start an ihren Platz
                return Err(tr!(
                    "Neue Fassung nicht an ihrem Platz ({e}); das Original liegt im Papierkorb, sie wird beim nächsten Start eingesetzt",
                    "New version not in place ({e}); the original is in the trash, it will be put in place on the next start"
                ));
            }
            discard();
            return revert(e.to_string());
        }
    } else {
        if let Err(e) = std::fs::rename(staging, target) {
            discard();
            return revert(e.to_string());
        }
        // Das Original nur entfernen, wenn die neue Datei wirklich eine andere
        // ist und vollständig an ihrem Platz liegt
        let in_place = std::fs::metadata(target).is_ok_and(|m| m.len() as i64 == swap.size)
            && !same_file::is_same_file(target, photo).unwrap_or(true);
        let removed = if in_place {
            remove(photo, to_trash)
        } else {
            Err(tr!(
                "{} ist nicht vollständig",
                "{} is incomplete",
                target.display()
            ))
        };
        if let Err(e) = removed {
            let _ = std::fs::remove_file(target);
            return revert(tr!(
                "Original nicht entfernt: {e}",
                "Original not removed: {e}"
            ));
        }
        follow_sidecars(&sidecars, photo, target);
    }
    if let Err(e) = catalog.locked().archive_finish(c.id) {
        // Die Dateien sind getauscht; `recover` schließt den Eintrag ab
        log::warn!("Archivieren von {}: {e}", target.display());
    }
    Ok(swap.size as u64)
}

/// Angaben der neuen Datei für den Katalog
fn swap_for(
    staging: &Path,
    target: &Path,
    change: &Change,
    to_trash: bool,
) -> Result<ArchiveSwap, String> {
    let meta = std::fs::metadata(staging).map_err(|e| e.to_string())?;
    let quick_hash = crate::metadata::quick_hash(staging).map_err(|e| e.to_string())?;
    Ok(ArchiveSwap {
        path: target.to_string_lossy().into_owned(),
        ext: change.ext.clone(),
        kind: change.kind,
        size: meta.len() as i64,
        // Umbenennen behält die Änderungszeit: So sieht der Scan die Datei als
        // unverändert
        mtime: crate::scanner::mtime_secs(&meta),
        quick_hash,
        orientation: change.orientation,
        to_trash,
    })
}

/// Begleitdateien mit vollem Namen („foto.cr3.xmp“) heißen danach wie die neue
/// Datei. „foto.xmp“ passt weiter, wenn der Namensstamm bleibt.
fn follow_sidecars(sidecars: &[PathBuf], photo: &Path, target: &Path) {
    let (Some(old), Some(new)) = (photo.file_name(), target.file_name()) else {
        return;
    };
    let full = format!("{}.xmp", old.to_string_lossy()).to_ascii_lowercase();
    for s in sidecars {
        let is_full = s
            .file_name()
            .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase() == full);
        if !is_full {
            continue;
        }
        let dest = s.with_file_name(format!("{}.xmp", new.to_string_lossy()));
        if dest.exists() {
            continue;
        }
        if let Err(e) = std::fs::rename(s, &dest) {
            log::warn!("{} nicht umbenannt: {e}", s.display());
        }
    }
}

/// Abgebrochene Tausche im Quellordner `root_id` abschließen oder zurücknehmen
/// – vor jedem Scan, damit er weder das Original als neues Foto aufnimmt noch
/// die neue Datei als fehlend markiert. `own`: auch Tausche dieses Prozesses
/// (nach einem Fehler mitten im Archivieren); sonst nur die anderer Prozesse,
/// denn die eigenen laufen vielleicht gerade.
pub fn recover(catalog: &Mutex<Catalog>, root_id: i64, own: bool) {
    let pending = match catalog.locked().pending_archives(root_id) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("Abgebrochenes Archivieren nicht geprüft: {e}");
            return;
        }
    };
    let me = std::process::id();
    for p in pending.iter().filter(|p| own || p.pid != me) {
        let outcome = recover_one(p);
        let res = match outcome {
            Outcome::Finished => catalog.locked().archive_finish(p.image_id),
            Outcome::Reverted => catalog.locked().archive_revert(p.image_id),
        };
        match res {
            Ok(()) => log::info!(
                "Abgebrochenes Archivieren von {}: {}",
                p.original_path,
                match outcome {
                    Outcome::Finished => "abgeschlossen",
                    Outcome::Reverted => "zurückgenommen",
                }
            ),
            Err(e) => log::warn!("Abgebrochenes Archivieren von {}: {e}", p.original_path),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Outcome {
    /// Die neue Datei liegt an ihrem Platz
    Finished,
    /// Das Foto zeigt wieder auf das Original
    Reverted,
}

/// Dateien eines abgebrochenen Tauschs in Ordnung bringen (ohne Katalogsperre)
fn recover_one(p: &PendingArchive) -> Outcome {
    let target = Path::new(&p.path);
    let photo = Path::new(&p.original_path);
    let staging = staging_path(target);
    let stats = |f: &Path| {
        std::fs::metadata(f)
            .ok()
            .map(|m| (m.len() as i64, crate::scanner::mtime_secs(&m)))
    };
    let is_new = |f: &Path| stats(f) == Some((p.size, p.mtime));
    let drop_staging = || {
        let _ = std::fs::remove_file(&staging);
    };
    if target == photo {
        return match stats(photo) {
            // Schon ersetzt
            Some(_) if is_new(photo) => {
                drop_staging();
                Outcome::Finished
            }
            // Noch das Original (oder von außen geändert)
            Some(_) => {
                drop_staging();
                Outcome::Reverted
            }
            // Original im Papierkorb, neue Fassung noch nicht an ihrem Platz
            None if staging.is_file() && std::fs::rename(&staging, photo).is_ok() => {
                Outcome::Finished
            }
            // Beides weg: Das Foto fehlt; das Original ist im Papierkorb
            None => Outcome::Reverted,
        };
    }
    let photo_there = std::fs::symlink_metadata(photo).is_ok();
    if target.exists() {
        if !photo_there {
            return Outcome::Finished;
        }
        // Beide da: Die neue Datei lässt sich jederzeit neu erzeugen, das
        // Original bleibt. Eine fremde Datei unter dem Namen bleibt unberührt.
        if is_new(target) && !same_file::is_same_file(target, photo).unwrap_or(true) {
            let _ = std::fs::remove_file(target);
        }
        drop_staging();
        return Outcome::Reverted;
    }
    if !photo_there && staging.is_file() && std::fs::rename(&staging, target).is_ok() {
        return Outcome::Finished;
    }
    drop_staging();
    Outcome::Reverted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests_support::catalog_with_images;

    fn join(root: &str, rel: &str) -> PathBuf {
        rel.split('/').fold(PathBuf::from(root), |a, c| a.join(c))
    }

    /// Katalog mit einem Foto, dessen Datei es gibt; dazu die Zwischendatei
    struct Setup {
        _tmp: tempfile::TempDir,
        cat: Mutex<Catalog>,
        root: String,
        c: ArchiveCandidate,
    }

    fn setup(rel: &str, content: &[u8]) -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let (cat, root, _) = catalog_with_images(tmp.path(), &[rel]);
        let photo = join(&root, rel);
        std::fs::create_dir_all(photo.parent().unwrap()).unwrap();
        std::fs::write(&photo, content).unwrap();
        let c = cat.archive_candidates(&root).unwrap().remove(0);
        Setup {
            _tmp: tmp,
            cat: Mutex::new(cat),
            root,
            c,
        }
    }

    fn change(ext: &str, kind: ImageKind) -> Change {
        Change {
            ext: ext.into(),
            kind,
            orientation: None,
        }
    }

    /// Papierkorb für Tests: verschiebt in einen Ordner daneben
    fn trash_into(dir: PathBuf) -> impl Fn(&Path, bool) -> Result<(), String> {
        move |p: &Path, to_trash: bool| {
            if to_trash {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::rename(p, dir.join(p.file_name().unwrap())).map_err(|e| e.to_string())
            } else {
                std::fs::remove_file(p).map_err(|e| e.to_string())
            }
        }
    }

    #[test]
    fn target_keeps_or_changes_the_extension() {
        let free = |_: &Path| false;
        let p = Path::new("x").join("IMG_1.JPG");
        assert_eq!(target_path(&p, "jpg", free).unwrap(), p);
        let p = Path::new("x").join("IMG_1.jpeg");
        assert_eq!(target_path(&p, "jpg", free).unwrap(), p);
        let raw = Path::new("x").join("IMG_1.CR3");
        assert_eq!(
            target_path(&raw, "dng", free).unwrap(),
            Path::new("x").join("IMG_1.dng")
        );
        // RAW+JPEG-Paar mit vorhandenem DNG: eigener Name
        let taken = |q: &Path| q.ends_with("IMG_1.dng");
        assert_eq!(
            target_path(&raw, "dng", taken).unwrap(),
            Path::new("x").join("IMG_1-2.dng")
        );
    }

    /// RAW → DNG: neue Datei unter neuem Namen, Original im Papierkorb,
    /// Begleitdatei mit vollem Namen zieht mit, Katalog zeigt auf die neue Datei
    #[test]
    fn new_name_replaces_original() {
        let s = setup("a/IMG_1.CR3", b"rohdaten-rohdaten");
        let photo = PathBuf::from(&s.c.path);
        let xmp = photo.with_file_name("IMG_1.CR3.xmp");
        std::fs::write(&xmp, b"<x/>").unwrap();
        let target = target_path(&photo, "dng", |p| p.exists()).unwrap();
        let staging = staging_path(&target);
        std::fs::write(&staging, b"klein").unwrap();
        let bin = photo.parent().unwrap().join("bin");
        let size = commit(
            &s.cat,
            &s.c,
            &staging,
            &target,
            &change("dng", ImageKind::Raw),
            true,
            &trash_into(bin.clone()),
        )
        .unwrap();
        assert_eq!(size, 5);
        assert_eq!(std::fs::read(&target).unwrap(), b"klein");
        assert!(!photo.exists() && !staging.exists());
        assert_eq!(
            std::fs::read(bin.join("IMG_1.CR3")).unwrap(),
            b"rohdaten-rohdaten"
        );
        assert!(target.with_file_name("IMG_1.dng.xmp").is_file());
        let cat = s.cat.lock().unwrap();
        let now = &cat.archive_candidates(&s.root).unwrap()[0];
        assert_eq!(now.path, target.to_string_lossy());
        assert_eq!(
            (now.ext.as_str(), now.kind, now.archived_from),
            ("dng", ImageKind::Raw, Some(s.c.size))
        );
        assert!(cat.pending_archives(s.c.root_id).unwrap().is_empty());
    }

    /// Gleiche Endung, endgültig: Ein Umbenennen ersetzt das Foto. Es wird
    /// nichts gelöscht, was nicht ersetzt ist (Quelle = Ziel).
    #[test]
    fn same_name_permanent_never_deletes_the_new_file() {
        let s = setup("IMG_2.jpg", b"grosses-jpeg-grosses-jpeg");
        let photo = PathBuf::from(&s.c.path);
        let staging = staging_path(&photo);
        std::fs::write(&staging, b"kleines").unwrap();
        let removed = std::cell::Cell::new(0);
        let remove = |_: &Path, _: bool| {
            removed.set(removed.get() + 1);
            Ok(())
        };
        commit(
            &s.cat,
            &s.c,
            &staging,
            &photo,
            &change("jpg", ImageKind::Raster),
            false,
            &remove,
        )
        .unwrap();
        assert_eq!(removed.get(), 0, "nichts entfernt");
        assert_eq!(std::fs::read(&photo).unwrap(), b"kleines");
        assert!(!staging.exists());
    }

    /// Gleiche Endung, Papierkorb: Original dort, neue Fassung an seinem Platz
    #[test]
    fn same_name_to_trash() {
        let s = setup("IMG_3.jpg", b"original-original");
        let photo = PathBuf::from(&s.c.path);
        let staging = staging_path(&photo);
        std::fs::write(&staging, b"neu").unwrap();
        let bin = photo.parent().unwrap().join("bin");
        commit(
            &s.cat,
            &s.c,
            &staging,
            &photo,
            &change("jpg", ImageKind::Raster),
            true,
            &trash_into(bin.clone()),
        )
        .unwrap();
        assert_eq!(std::fs::read(&photo).unwrap(), b"neu");
        assert_eq!(
            std::fs::read(bin.join("IMG_3.jpg")).unwrap(),
            b"original-original"
        );
    }

    /// Lässt sich das Original nicht entfernen, bleibt alles beim Alten
    #[test]
    fn failed_removal_keeps_everything() {
        let s = setup("a/IMG_4.NEF", b"roh");
        let photo = PathBuf::from(&s.c.path);
        let target = target_path(&photo, "dng", |p| p.exists()).unwrap();
        let staging = staging_path(&target);
        std::fs::write(&staging, b"neu").unwrap();
        let fail = |_: &Path, _: bool| Err("gesperrt".to_string());
        assert!(
            commit(
                &s.cat,
                &s.c,
                &staging,
                &target,
                &change("dng", ImageKind::Raw),
                true,
                &fail
            )
            .is_err()
        );
        assert_eq!(std::fs::read(&photo).unwrap(), b"roh");
        assert!(!target.exists() && !staging.exists());
        let cat = s.cat.lock().unwrap();
        assert_eq!(cat.archive_candidates(&s.root).unwrap()[0], s.c);
        assert!(cat.pending_archives(s.c.root_id).unwrap().is_empty());
    }

    /// Eine fremde Datei unter dem Zielnamen wird nie ersetzt
    #[test]
    fn never_overwrites_another_file() {
        let s = setup("IMG_5.CR3", b"roh");
        let photo = PathBuf::from(&s.c.path);
        let target = photo.with_extension("dng");
        std::fs::write(&target, b"anderes foto").unwrap();
        let staging = staging_path(&target);
        std::fs::write(&staging, b"neu").unwrap();
        let ok = |_: &Path, _: bool| Ok(());
        assert!(
            commit(
                &s.cat,
                &s.c,
                &staging,
                &target,
                &change("dng", ImageKind::Raw),
                false,
                &ok
            )
            .is_err()
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"anderes foto");
        assert_eq!(std::fs::read(&photo).unwrap(), b"roh");
    }

    /// Abbruch an jeder Stelle: Danach gibt es das Foto genau einmal, und der
    /// Katalog zeigt auf die Datei, die da ist
    #[test]
    fn recovery_after_a_crash() {
        // Simuliert einen Abbruch, nachdem `archive_begin` eingetragen hat;
        // `step` bewegt die Dateien so weit, wie der Lauf gekommen war
        let crash = |rel: &str, ext: &str, step: &dyn Fn(&Path, &Path, &Path)| {
            let s = setup(rel, b"original");
            let photo = PathBuf::from(&s.c.path);
            let target = target_path(&photo, ext, |p| p.exists()).unwrap();
            let staging = staging_path(&target);
            std::fs::write(&staging, b"neu").unwrap();
            let swap = swap_for(&staging, &target, &change(ext, ImageKind::Raw), true).unwrap();
            {
                let mut cat = s.cat.lock().unwrap();
                cat.archive_begin(&s.c, &swap).unwrap();
                // Anderer Prozess: sonst gilt der Tausch als laufend
                cat.conn.execute("UPDATE archived SET pid = 1", []).unwrap();
            }
            step(&photo, &staging, &target);
            recover(&s.cat, s.c.root_id, false);
            let cat = s.cat.lock().unwrap();
            assert!(cat.pending_archives(s.c.root_id).unwrap().is_empty());
            let now = cat.archive_candidates(&s.root).unwrap().remove(0);
            let files: Vec<_> = std::fs::read_dir(photo.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            let content = std::fs::read(&photo).ok();
            (now, files, photo, target, content)
        };
        // Neuer Name, abgebrochen vor dem Umbenennen: zurück zum Original
        let (now, files, photo, _, _) = crash("IMG.CR3", "dng", &|_, _, _| {});
        assert_eq!(
            (now.path, files),
            (
                photo.to_string_lossy().into_owned(),
                vec!["IMG.CR3".to_string()]
            )
        );
        // … nach dem Umbenennen, Original noch da: zurück, neue Datei weg
        let (now, files, photo, _, _) =
            crash("IMG.CR3", "dng", &|_, s, t| std::fs::rename(s, t).unwrap());
        assert_eq!(
            (now.path, files),
            (
                photo.to_string_lossy().into_owned(),
                vec!["IMG.CR3".to_string()]
            )
        );
        // … Original schon entfernt: abgeschlossen
        let (now, files, _, target, _) = crash("IMG.CR3", "dng", &|p, s, t| {
            std::fs::rename(s, t).unwrap();
            std::fs::remove_file(p).unwrap();
        });
        assert_eq!(
            (now.path, files),
            (
                target.to_string_lossy().into_owned(),
                vec!["IMG.dng".to_string()]
            )
        );
        assert_eq!(now.archived_from, Some(1000));
        // Gleicher Name, Original im Papierkorb, neue Fassung noch Zwischendatei:
        // wird eingesetzt
        let (now, files, _, _, content) = crash("IMG.jpg", "jpg", &|p, _, _| {
            std::fs::remove_file(p).unwrap()
        });
        assert_eq!(files, vec!["IMG.jpg".to_string()]);
        assert_eq!(content.as_deref(), Some(&b"neu"[..]));
        assert_eq!(now.archived_from, Some(1000));
        // Gleicher Name, nichts getauscht: zurück, Zwischendatei weg
        let (now, files, _, _, content) = crash("IMG.jpg", "jpg", &|_, _, _| {});
        assert_eq!(
            (now.size, now.archived_from, files),
            (1000, None, vec!["IMG.jpg".to_string()])
        );
        assert_eq!(content.as_deref(), Some(&b"original"[..]));
    }

    /// Laufende Tausche dieses Prozesses bleiben unberührt
    #[test]
    fn recovery_leaves_running_swaps_alone() {
        let s = setup("IMG.CR3", b"original");
        let photo = PathBuf::from(&s.c.path);
        let target = photo.with_extension("dng");
        let staging = staging_path(&target);
        std::fs::write(&staging, b"neu").unwrap();
        let swap = swap_for(&staging, &target, &change("dng", ImageKind::Raw), true).unwrap();
        s.cat.lock().unwrap().archive_begin(&s.c, &swap).unwrap();
        recover(&s.cat, s.c.root_id, false);
        assert_eq!(
            s.cat
                .lock()
                .unwrap()
                .pending_archives(s.c.root_id)
                .unwrap()
                .len(),
            1
        );
        assert!(staging.exists());
        recover(&s.cat, s.c.root_id, true);
        assert!(
            s.cat
                .lock()
                .unwrap()
                .pending_archives(s.c.root_id)
                .unwrap()
                .is_empty()
        );
    }
}
