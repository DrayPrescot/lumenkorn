//! Doppelte Dateien beim Archivieren: Von Dateien mit genau gleichem Inhalt
//! bleibt eine, die anderen entfernt `src-tauri/src/archive.rs` samt
//! Katalogeintrag (wie abgelehnte Fotos).
//!
//! Gleich heißt: Byte für Byte derselbe Inhalt und doch zwei verschiedene
//! Dateien. Ein harter Link oder ein anders geschriebener Pfad zur selben Datei
//! ist keine Kopie – wer dort „die andere“ entfernt, löscht das Foto selbst.
//! Der Katalog liefert nur Verdächtige (gleiche Größe, gleicher schneller Hash
//! über Anfang und Ende); entschieden wird an den Dateien, kurz vor dem
//! Entfernen ([`identical`]).

use crate::catalog::{ArchiveCandidate, DuplicateInfo};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Gruppen möglicher Kopien laut Katalog: gleiche Größe und gleicher
/// schneller Hash, vorhanden, nicht leer. Indizes in `c`, in der Reihenfolge
/// von `c`.
pub fn suspects(c: &[ArchiveCandidate]) -> Vec<Vec<usize>> {
    let mut by: HashMap<(i64, &str), Vec<usize>> = HashMap::new();
    for (i, x) in c.iter().enumerate() {
        if x.missing || x.size <= 0 || x.quick_hash.is_empty() {
            continue;
        }
        by.entry((x.size, x.quick_hash.as_str()))
            .or_default()
            .push(i);
    }
    let mut out: Vec<Vec<usize>> = by.into_values().filter(|g| g.len() > 1).collect();
    out.sort_by_key(|g| g[0]);
    out
}

/// Eine Gruppe gleicher Dateien: welche bleibt, welche gehen (Indizes in den
/// Kandidaten)
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub keep: usize,
    pub remove: Vec<usize>,
}

/// Was mit den möglichen Kopien in `c` geschähe, nach den Angaben des
/// Katalogs (`info` je Foto-ID). Fotos mit gesichertem Original werden nie
/// entfernt; Gruppen ohne etwas zu entfernen fallen weg.
pub fn plan(c: &[ArchiveCandidate], info: &HashMap<i64, DuplicateInfo>) -> Vec<Plan> {
    suspects(c)
        .into_iter()
        .filter_map(|g| {
            let members: Vec<(&str, &DuplicateInfo)> = g
                .iter()
                .map(|&i| Some((c[i].path.as_str(), info.get(&c[i].id)?)))
                .collect::<Option<_>>()?;
            let k = keeper(&members);
            let remove: Vec<usize> = g
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != k && !members[j].1.saved_original)
                .map(|(_, &i)| i)
                .collect();
            (!remove.is_empty()).then_some(Plan { keep: g[k], remove })
        })
        .collect()
}

/// Welches Foto einer Gruppe bleibt (Index in `members`): nicht abgelehnt vor
/// abgelehnt, dann das mit gesichertem Original, mit Bearbeitung, höherer
/// Bewertung, Markierung, mehr Schlagworten von Hand, Titel oder Ort. Bei
/// Gleichstand der kürzere Dateiname („IMG_1.jpg“ vor „IMG_1 (1).jpg“), der
/// kürzere Pfad, zuletzt der Pfad selbst – so ist die Wahl immer dieselbe.
pub fn keeper(members: &[(&str, &DuplicateInfo)]) -> usize {
    let rank = |(path, d): &(&str, &DuplicateInfo)| {
        let name = Path::new(path)
            .file_name()
            .map_or(path.len(), |n| n.to_string_lossy().chars().count());
        (
            d.flag == -1,
            !d.saved_original,
            !d.edited,
            Reverse(d.rating),
            d.flag != 1,
            Reverse(d.manual_tags),
            !d.described,
            name,
            path.chars().count(),
            path.to_string(),
        )
    };
    members
        .iter()
        .enumerate()
        .min_by_key(|(_, m)| rank(m))
        .map_or(0, |(i, _)| i)
}

/// Prüft mögliche Kopien an den Dateien selbst; `files`: Pfad und Größe laut
/// Katalog. Liefert die Gruppen (Indizes in `files`), deren Dateien wirklich
/// gleich sind: Größe wie im Katalog, derselbe Inhalt (BLAKE3 der ganzen
/// Datei), und jede eine eigene Datei. Was es unter zwei Pfaden der Liste gibt
/// (harter Link, anders geschriebener Pfad), bleibt außen vor, ebenso
/// unlesbare Dateien. Nach `cancel` leer.
pub fn identical(files: &[(&Path, i64)], cancel: &AtomicBool) -> Vec<Vec<usize>> {
    // Dieselbe Datei unter zwei Pfaden: beide auslassen. Die Griffe sind nach
    // diesem Block wieder zu – offene Dateien ließen sich unter Windows nicht
    // in den Papierkorb verschieben.
    let distinct: Vec<bool> = {
        let handles: Vec<Option<same_file::Handle>> = files
            .iter()
            .map(|(p, _)| same_file::Handle::from_path(p).ok())
            .collect();
        (0..files.len())
            .map(|i| {
                handles[i].as_ref().is_some_and(|h| {
                    !handles
                        .iter()
                        .enumerate()
                        .any(|(j, o)| j != i && o.as_ref() == Some(h))
                })
            })
            .collect()
    };
    let mut by: HashMap<blake3::Hash, Vec<usize>> = HashMap::new();
    for (i, (p, size)) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        if !distinct[i] || std::fs::metadata(p).map(|m| m.len() as i64).ok() != Some(*size) {
            continue;
        }
        match content_hash(p, cancel) {
            Ok(h) => by.entry(h).or_default().push(i),
            Err(e) => log::warn!("{} nicht geprüft: {e}", p.display()),
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let mut out: Vec<Vec<usize>> = by.into_values().filter(|g| g.len() > 1).collect();
    out.sort_by_key(|g| g[0]);
    out
}

/// BLAKE3 der ganzen Datei; bricht bei `cancel` ab
fn content_hash(p: &Path, cancel: &AtomicBool) -> std::io::Result<blake3::Hash> {
    let mut f = std::fs::File::open(p)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        match f.read(&mut buf)? {
            0 => return Ok(h.finalize()),
            n => {
                h.update(&buf[..n]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests_support::catalog_with_images;
    use crate::model::TagSource;

    fn cand(id: i64, path: &str, size: i64, hash: &str) -> ArchiveCandidate {
        ArchiveCandidate {
            id,
            root_id: 1,
            path: path.into(),
            kind: crate::formats::ImageKind::Raster,
            ext: "jpg".into(),
            size,
            mtime: 0,
            quick_hash: hash.into(),
            orientation: None,
            width: None,
            height: None,
            missing: false,
            archived_from: None,
        }
    }

    fn info(id: i64) -> DuplicateInfo {
        DuplicateInfo {
            id,
            ..Default::default()
        }
    }

    #[test]
    fn suspects_need_same_size_and_hash() {
        let mut gone = cand(5, "e.jpg", 10, "a");
        gone.missing = true;
        let c = [
            cand(1, "a.jpg", 10, "a"),
            cand(2, "b.jpg", 10, "a"),
            cand(3, "c.jpg", 11, "a"),
            cand(4, "d.jpg", 10, "b"),
            gone,
            cand(6, "f.jpg", 0, ""),
            cand(7, "g.jpg", 0, ""),
            cand(8, "h.jpg", 10, "a"),
        ];
        assert_eq!(suspects(&c), vec![vec![0, 1, 7]]);
    }

    #[test]
    fn keeps_the_photo_with_the_most_work() {
        let pick = |a: DuplicateInfo, b: DuplicateInfo| keeper(&[("x/a.jpg", &a), ("x/b.jpg", &b)]);
        // Ohne Unterschied: der erste nach Namen
        assert_eq!(pick(info(1), info(2)), 0);
        let edited = DuplicateInfo {
            edited: true,
            ..info(2)
        };
        assert_eq!(pick(info(1), edited.clone()), 1);
        // Abgelehnt verliert auch mit Bearbeitung
        let rejected = DuplicateInfo { flag: -1, ..edited };
        assert_eq!(pick(info(1), rejected), 0);
        let rated = DuplicateInfo {
            rating: 3,
            ..info(2)
        };
        assert_eq!(pick(info(1), rated), 1);
        let tagged = DuplicateInfo {
            manual_tags: 2,
            ..info(2)
        };
        assert_eq!(pick(info(1), tagged), 1);
        // „IMG_1 (1).jpg“ ist die Kopie, auch wenn es vorn steht
        let a = info(1);
        assert_eq!(keeper(&[("x/IMG_1 (1).jpg", &a), ("x/IMG_1.jpg", &a)]), 1);
    }

    #[test]
    fn plan_never_removes_a_saved_original() {
        let c = [
            cand(1, "a.jpg", 10, "h"),
            cand(2, "b.jpg", 10, "h"),
            cand(3, "c.jpg", 10, "h"),
            cand(4, "d.jpg", 10, "i"),
        ];
        let mut map: HashMap<i64, DuplicateInfo> = (1..=4).map(|i| (i, info(i))).collect();
        map.get_mut(&2).unwrap().saved_original = true;
        // b bleibt (gesichertes Original zählt), a und c gehen
        assert_eq!(
            plan(&c, &map),
            vec![Plan {
                keep: 1,
                remove: vec![0, 2]
            }]
        );
        map.get_mut(&1).unwrap().saved_original = true;
        map.get_mut(&3).unwrap().saved_original = true;
        assert!(plan(&c, &map).is_empty(), "nichts darf weg");
        // Ohne Angaben aus dem Katalog keine Entscheidung
        map.remove(&1);
        assert!(plan(&c, &map).is_empty());
    }

    #[test]
    fn identical_checks_the_whole_content() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |n: &str, d: &[u8]| {
            let p = tmp.path().join(n);
            std::fs::write(&p, d).unwrap();
            p
        };
        // Gleich bis auf die Mitte: der schnelle Hash sähe das nicht
        let mut big = vec![7u8; 300_000];
        let a = write("a.jpg", &big);
        let b = write("b.jpg", &big);
        big[150_000] = 8;
        let c = write("c.jpg", &big);
        let d = write("d.jpg", b"kurz");
        let n = big.len() as i64;
        let files = [(&*a, n), (&*b, n), (&*c, n), (&*d, 4)];
        let no = AtomicBool::new(false);
        assert_eq!(identical(&files, &no), vec![vec![0, 1]]);
        // Größe anders als im Katalog: von außen geändert, nicht anfassen
        assert!(identical(&[(&*a, n), (&*b, n + 1)], &no).is_empty());
        // Fehlende Datei
        let e = tmp.path().join("fehlt.jpg");
        assert!(identical(&[(&*a, n), (&*e, n)], &no).is_empty());
        // Abgebrochen
        assert!(identical(&files, &AtomicBool::new(true)).is_empty());
    }

    /// Dieselbe Datei unter zwei Pfaden ist keine Kopie: Weder ein harter Link
    /// noch derselbe Pfad zweimal darf je als „die andere“ gelten
    #[test]
    fn the_same_file_twice_is_no_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.jpg");
        std::fs::write(&a, b"bilddaten").unwrap();
        let link = tmp.path().join("link.jpg");
        let copy = tmp.path().join("kopie.jpg");
        std::fs::write(&copy, b"bilddaten").unwrap();
        let no = AtomicBool::new(false);
        assert!(identical(&[(&*a, 9), (&*a, 9)], &no).is_empty());
        if std::fs::hard_link(&a, &link).is_ok() {
            assert!(identical(&[(&*a, 9), (&*link, 9)], &no).is_empty());
            // Mit einer echten Kopie daneben: nur sie zählt, und allein ist sie keine Gruppe
            assert!(identical(&[(&*a, 9), (&*link, 9), (&*copy, 9)], &no).is_empty());
        }
        assert_eq!(identical(&[(&*a, 9), (&*copy, 9)], &no), vec![vec![0, 1]]);
    }

    #[test]
    fn merge_takes_rating_flag_and_manual_keywords() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut cat, _, ids) = catalog_with_images(tmp.path(), &["a.jpg", "b.jpg", "c.jpg"]);
        let (keep, b, c) = (ids[0], ids[1], ids[2]);
        cat.set_rating(&[keep], 2).unwrap();
        cat.set_rating(&[b], 4).unwrap();
        cat.set_flag(&[c], 1).unwrap();
        cat.add_tag(b, "Urlaub", TagSource::Manual, None).unwrap();
        cat.add_tag(keep, "Strand", TagSource::Ai, Some(0.9))
            .unwrap();
        cat.add_tag(c, "Strand", TagSource::Manual, None).unwrap();
        cat.add_tag(c, "Himmel", TagSource::Ai, Some(0.8)).unwrap();
        let before = cat.duplicate_info(&[keep]).unwrap();
        assert_eq!(before[0].manual_tags, 0);
        cat.merge_duplicates(keep, &[b, c]).unwrap();
        let after = &cat.duplicate_info(&[keep]).unwrap()[0];
        assert_eq!((after.rating, after.flag, after.manual_tags), (4, 1, 2));
        let mut tags: Vec<(String, TagSource)> = cat
            .image_tags(keep)
            .unwrap()
            .into_iter()
            .map(|t| (t.name, t.source))
            .collect();
        tags.sort_by(|x, y| x.0.cmp(&y.0));
        // KI-Schlagworte der Kopien kommen nicht mit, „Strand“ gilt jetzt als von Hand
        assert_eq!(
            tags,
            vec![
                ("Strand".to_string(), TagSource::Manual),
                ("Urlaub".to_string(), TagSource::Manual)
            ]
        );
        // Abgelehnt bleibt abgelehnt, auch wenn eine Kopie markiert war
        cat.set_flag(&[keep], -1).unwrap();
        cat.merge_duplicates(keep, &[c]).unwrap();
        assert_eq!(cat.duplicate_info(&[keep]).unwrap()[0].flag, -1);
    }
}
