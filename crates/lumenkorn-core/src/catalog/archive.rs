//! Archivierte Fotos: Die Datei eines Fotos wurde durch eine stark komprimierte
//! Fassung ersetzt (`lumenkorn_develop::archive`), Bewertung, Schlagworte,
//! Personen und Bearbeitung bleiben am selben Eintrag. Die Tabelle `archived`
//! ist zugleich Merker („schon archiviert“) und Journal: Während die Dateien
//! getauscht werden, steht `pending` und alles, was es braucht, um nach einem
//! Absturz den alten Stand wiederherzustellen (`crate::archive::recover`). Die
//! Dateien selbst bewegt `crate::archive`.

use super::*;

/// Was das Archivieren über ein Foto wissen muss
#[derive(Debug, Clone, PartialEq)]
pub struct ArchiveCandidate {
    pub id: i64,
    pub root_id: i64,
    pub path: String,
    pub kind: ImageKind,
    pub ext: String,
    pub size: i64,
    pub mtime: i64,
    pub quick_hash: String,
    pub orientation: Option<i64>,
    /// Bildmaße laut Katalog (für die Schätzung der neuen Größe)
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub missing: bool,
    /// Schon archiviert: Größe der Datei davor
    pub archived_from: Option<i64>,
}

/// Neue Datei eines Fotos beim Archivieren
#[derive(Debug, Clone, PartialEq)]
pub struct ArchiveSwap {
    /// Neuer Pfad (gleicher Ordner; derselbe, wenn die Endung bleibt)
    pub path: String,
    pub ext: String,
    pub kind: ImageKind,
    pub size: i64,
    pub mtime: i64,
    pub quick_hash: String,
    /// Neue EXIF-Lage, wenn das Bild aufgerichtet gespeichert wird
    pub orientation: Option<i64>,
    /// Original in den Papierkorb (sonst endgültig gelöscht)
    pub to_trash: bool,
}

/// Angaben zum Original im Journal: Pfad, Endung, Art, Größe, Änderungszeit,
/// schneller Hash, EXIF-Lage
type OriginalRow = (String, String, String, i64, i64, String, Option<i64>);

/// Ein Tausch, der noch läuft oder abgebrochen wurde
#[derive(Debug, Clone, PartialEq)]
pub struct PendingArchive {
    pub image_id: i64,
    /// Jetziger Pfad laut Katalog (die neue Datei)
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub original_path: String,
    pub original_size: i64,
    pub original_mtime: i64,
    pub to_trash: bool,
    /// Prozess, der den Tausch begonnen hat
    pub pid: u32,
}

impl Catalog {
    /// Fotos im Ordner `dir` samt Unterordnern, nach Pfad
    pub fn archive_candidates(&self, dir: &str) -> Result<Vec<ArchiveCandidate>> {
        let mut args = Vec::new();
        let filter = dir_filter(&paths::trim_dir(dir), true, &mut args);
        let mut st = self.conn.prepare(&format!(
            "SELECT i.id, i.root_id, i.path, i.kind, i.ext, i.size, i.mtime, i.quick_hash,
                    i.orientation, i.missing, a.original_size, i.width, i.height
             FROM images i LEFT JOIN archived a ON a.image_id = i.id AND a.pending = 0
             WHERE {filter} ORDER BY i.path"
        ))?;
        let rows = st.query_map(params_from_iter(args), |r| {
            Ok(ArchiveCandidate {
                id: r.get(0)?,
                root_id: r.get(1)?,
                path: r.get(2)?,
                kind: ImageKind::parse(&r.get::<_, String>(3)?),
                ext: r.get(4)?,
                size: r.get(5)?,
                mtime: r.get(6)?,
                quick_hash: r.get(7)?,
                orientation: r.get(8)?,
                missing: r.get(9)?,
                archived_from: r.get(10)?,
                width: r.get(11)?,
                height: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Den Tausch eintragen, bevor eine Datei bewegt wird: Das Foto zeigt danach
    /// auf die neue Datei, das Journal hält das Original fest. Die
    /// Dateiüberwachung kennt den neuen Pfad so schon, wenn die Datei erscheint.
    pub fn archive_begin(&mut self, c: &ArchiveCandidate, swap: &ArchiveSwap) -> Result<()> {
        let t = now();
        let file_name = Path::new(&swap.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO archived (image_id, original_path, original_ext, original_kind,
                                       original_size, original_mtime, original_hash,
                                       original_orientation, size, pending, to_trash, pid,
                                       created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11, ?12)
                 ON CONFLICT(image_id) DO UPDATE SET
                    original_path = ?2, original_ext = ?3, original_kind = ?4,
                    original_size = ?5, original_mtime = ?6, original_hash = ?7,
                    original_orientation = ?8, size = ?9, pending = 1, to_trash = ?10,
                    pid = ?11, created_at = ?12",
                params![
                    c.id,
                    c.path,
                    c.ext,
                    c.kind.as_str(),
                    c.size,
                    c.mtime,
                    c.quick_hash,
                    c.orientation,
                    swap.size,
                    swap.to_trash,
                    std::process::id(),
                    t
                ],
            )?;
            tx.execute(
                "UPDATE images SET path = ?2, file_name = ?3, ext = ?4, kind = ?5, size = ?6,
                        mtime = ?7, quick_hash = ?8,
                        orientation = CASE WHEN ?9 THEN ?10 ELSE orientation END,
                        missing = 0, thumb_state = 0
                 WHERE id = ?1",
                params![
                    c.id,
                    swap.path,
                    file_name,
                    swap.ext,
                    swap.kind.as_str(),
                    swap.size,
                    swap.mtime,
                    swap.quick_hash,
                    swap.orientation.is_some(),
                    swap.orientation
                ],
            )?;
            Ok(())
        })
    }

    /// Die Dateien sind getauscht
    pub fn archive_finish(&self, id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE archived SET pending = 0 WHERE image_id = ?1", [id])?;
        Ok(())
    }

    /// Tausch zurücknehmen: Das Foto zeigt wieder auf das Original, das Journal
    /// entfällt. Ohne laufenden Tausch geschieht nichts.
    pub fn archive_revert(&mut self, id: i64) -> Result<()> {
        self.with_tx(|tx| {
            let row: Option<OriginalRow> = tx
                .query_row(
                    "SELECT original_path, original_ext, original_kind, original_size,
                            original_mtime, original_hash, original_orientation
                     FROM archived WHERE image_id = ?1 AND pending = 1",
                    [id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                        ))
                    },
                )
                .optional()?;
            let Some((path, ext, kind, size, mtime, hash, orientation)) = row else {
                return Ok(());
            };
            let file_name = Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            tx.execute(
                "UPDATE images SET path = ?2, file_name = ?3, ext = ?4, kind = ?5, size = ?6,
                        mtime = ?7, quick_hash = ?8, orientation = ?9, thumb_state = 0
                 WHERE id = ?1",
                params![
                    id,
                    path,
                    file_name,
                    ext,
                    kind,
                    size,
                    mtime,
                    hash,
                    orientation
                ],
            )?;
            tx.execute("DELETE FROM archived WHERE image_id = ?1", [id])?;
            Ok(())
        })
    }

    /// Archivieren lohnt nicht (die Datei ist schon kompakt): als archiviert
    /// merken, damit ein weiterer Durchgang sie nicht erneut versucht.
    pub fn archive_mark_unchanged(&self, c: &ArchiveCandidate) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO archived
                (image_id, original_path, original_ext, original_kind, original_size,
                 original_mtime, original_hash, original_orientation, size, pending,
                 to_trash, pid, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?5, 0, 0, 0, ?9)",
            params![
                c.id,
                c.path,
                c.ext,
                c.kind.as_str(),
                c.size,
                c.mtime,
                c.quick_hash,
                c.orientation,
                now()
            ],
        )?;
        Ok(())
    }

    /// Laufende oder abgebrochene Tausche im Quellordner `root_id`
    pub fn pending_archives(&self, root_id: i64) -> Result<Vec<PendingArchive>> {
        let mut st = self.conn.prepare_cached(
            "SELECT a.image_id, i.path, i.size, i.mtime, a.original_path, a.original_size,
                    a.original_mtime, a.to_trash, a.pid
             FROM archived a JOIN images i ON i.id = a.image_id
             WHERE a.pending = 1 AND i.root_id = ?1",
        )?;
        let rows = st.query_map([root_id], |r| {
            Ok(PendingArchive {
                image_id: r.get(0)?,
                path: r.get(1)?,
                size: r.get(2)?,
                mtime: r.get(3)?,
                original_path: r.get(4)?,
                original_size: r.get(5)?,
                original_mtime: r.get(6)?,
                to_trash: r.get(7)?,
                pid: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Pfade, die ein laufender Tausch gerade bewegt: neue Datei und Original.
    /// Der Scan lässt sie aus, sonst legte er das Original als neues Foto an
    /// oder nähme die halb getauschte Datei als geändert auf.
    pub(crate) fn archive_busy_paths(&self, root_id: i64) -> Result<HashSet<String>> {
        Ok(self
            .pending_archives(root_id)?
            .into_iter()
            .flat_map(|p| [p.path, p.original_path])
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests_support::catalog_with_images;

    #[test]
    fn begin_finish_and_revert() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut cat, root, ids) =
            catalog_with_images(tmp.path(), &["a/IMG_1.CR3", "a/b/IMG_2.jpg", "c/IMG_3.jpg"]);
        let p = |rel: &str| {
            rel.split('/')
                .fold(std::path::PathBuf::from(&root), |a, c| a.join(c))
                .to_string_lossy()
                .into_owned()
        };
        let cands = cat.archive_candidates(&p("a")).unwrap();
        assert_eq!(
            cands.iter().map(|c| c.id).collect::<Vec<_>>(),
            [ids[0], ids[1]]
        );
        let c = cands[0].clone();
        assert_eq!(c.archived_from, None);
        let swap = ArchiveSwap {
            path: p("a/IMG_1.dng"),
            ext: "dng".into(),
            kind: ImageKind::Raw,
            size: 7,
            mtime: 99,
            quick_hash: "neu".into(),
            orientation: None,
            to_trash: true,
        };
        cat.archive_begin(&c, &swap).unwrap();
        let pend = cat.pending_archives(c.root_id).unwrap();
        assert_eq!(pend.len(), 1);
        assert_eq!(
            (&pend[0].path, &pend[0].original_path),
            (&p("a/IMG_1.dng"), &p("a/IMG_1.CR3"))
        );
        assert_eq!(pend[0].pid, std::process::id());
        let busy = cat.archive_busy_paths(c.root_id).unwrap();
        assert!(busy.contains(&p("a/IMG_1.dng")) && busy.contains(&p("a/IMG_1.CR3")));
        // Zurück: alles wie vorher
        cat.archive_revert(c.id).unwrap();
        assert!(cat.pending_archives(c.root_id).unwrap().is_empty());
        assert_eq!(cat.archive_candidates(&p("a")).unwrap()[0], c);
        // Noch einmal, diesmal fertig
        cat.archive_begin(&c, &swap).unwrap();
        cat.archive_finish(c.id).unwrap();
        assert!(cat.archive_busy_paths(c.root_id).unwrap().is_empty());
        let after = &cat.archive_candidates(&p("a")).unwrap()[0];
        assert_eq!(after.path, p("a/IMG_1.dng"));
        assert_eq!((after.size, after.archived_from), (7, Some(c.size)));
        // Zurücknehmen ohne laufenden Tausch ändert nichts
        cat.archive_revert(c.id).unwrap();
        assert_eq!(&cat.archive_candidates(&p("a")).unwrap()[0], after);
        // Lohnt nicht: gemerkt, Datei unverändert
        let jpg = cands[1].clone();
        cat.archive_mark_unchanged(&jpg).unwrap();
        let again = &cat.archive_candidates(&p("a")).unwrap()[1];
        assert_eq!(
            (again.path.as_str(), again.archived_from),
            (jpg.path.as_str(), Some(jpg.size))
        );
    }
}
