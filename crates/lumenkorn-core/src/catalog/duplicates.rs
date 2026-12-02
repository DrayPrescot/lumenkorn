//! Doppelte Dateien beim Archivieren (`crate::dedup`): was über jedes Foto
//! zählt, damit von gleichen Dateien das mit der meisten Arbeit bleibt, und was
//! sich von den entfernten Kopien auf es übertragen lässt.

use super::*;

/// Was über ein Foto zählt, wenn von gleichen Dateien eine bleiben soll
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DuplicateInfo {
    pub id: i64,
    pub rating: i64,
    /// −1 abgelehnt, 0 keine, 1 markiert
    pub flag: i64,
    /// Hat eine Bearbeitung (wie der Filter „bearbeitet“)
    pub edited: bool,
    /// Schlagworte von Hand
    pub manual_tags: i64,
    /// Titel oder Beschreibung, oder ein von Hand gesetzter Ort
    pub described: bool,
    /// Bearbeitung ins Original übernommen: Das gesicherte Original gehört zu
    /// diesem Eintrag, er wird nie als Kopie entfernt
    pub saved_original: bool,
}

impl Catalog {
    /// [`DuplicateInfo`] der Fotos `ids` (unbekannte fehlen in der Liste)
    pub fn duplicate_info(&self, ids: &[i64]) -> Result<Vec<DuplicateInfo>> {
        let list = serde_json::to_string(ids)?;
        let mut st = self.conn.prepare(
            "SELECT i.id, i.rating, i.flag,
                    EXISTS (SELECT 1 FROM edits e WHERE e.image_id = i.id AND e.is_current = 1),
                    (SELECT COUNT(*) FROM image_tags t
                     WHERE t.image_id = i.id AND t.source = 'manual'),
                    COALESCE(i.gps_source, '') = 'manual'
                        OR EXISTS (SELECT 1 FROM image_meta m WHERE m.image_id = i.id
                                   AND (COALESCE(m.title, '') != ''
                                        OR COALESCE(m.description, '') != '')),
                    EXISTS (SELECT 1 FROM originals o WHERE o.image_id = i.id)
             FROM images i WHERE i.id IN (SELECT value FROM json_each(?1))",
        )?;
        let rows = st.query_map([list], |r| {
            Ok(DuplicateInfo {
                id: r.get(0)?,
                rating: r.get(1)?,
                flag: r.get(2)?,
                edited: r.get(3)?,
                manual_tags: r.get(4)?,
                described: r.get(5)?,
                saved_original: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Überträgt von den Kopien `from` auf das bleibende Foto `keep`, was sich
    /// zusammenführen lässt: die höchste Bewertung, eine Markierung (wenn
    /// `keep` weder markiert noch abgelehnt ist) und die Schlagworte von Hand.
    /// Bearbeitung, Gesichter und Ort bleiben die von `keep`.
    pub fn merge_duplicates(&mut self, keep: i64, from: &[i64]) -> Result<()> {
        let list = serde_json::to_string(from)?;
        self.with_tx(|tx| {
            tx.execute(
                "UPDATE images SET
                    rating = MAX(rating, COALESCE((SELECT MAX(rating) FROM images
                                 WHERE id IN (SELECT value FROM json_each(?2))), 0)),
                    flag = CASE WHEN flag = 0 AND EXISTS (SELECT 1 FROM images
                                     WHERE id IN (SELECT value FROM json_each(?2)) AND flag = 1)
                                THEN 1 ELSE flag END
                 WHERE id = ?1",
                params![keep, list],
            )?;
            tx.execute(
                "INSERT INTO image_tags (image_id, tag_id, source, confidence)
                 SELECT ?1, tag_id, 'manual', NULL FROM image_tags
                 WHERE image_id IN (SELECT value FROM json_each(?2)) AND source = 'manual'
                 ON CONFLICT(image_id, tag_id) DO UPDATE SET source = 'manual', confidence = NULL",
                params![keep, list],
            )?;
            Ok(())
        })
    }
}
