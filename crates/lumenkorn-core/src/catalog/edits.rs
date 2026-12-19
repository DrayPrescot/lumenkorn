//! Bearbeitungen, Schnappschüsse und Presets.

use super::*;

impl Catalog {
    // ------------------------------------------------------------------
    // Bearbeitungen (non-destruktiv)
    // ------------------------------------------------------------------

    pub fn current_edit(&self, image_id: i64) -> Result<Option<Edit>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, image_id, name, params, is_current, created_at, updated_at
                 FROM edits WHERE image_id = ?1 AND is_current = 1",
                [image_id],
                edit_from_row,
            )
            .optional()?)
    }

    /// Legt einen benannten Snapshot des aktuellen Zustands an.
    pub fn create_snapshot(&self, image_id: i64, name: &str) -> Result<Edit> {
        let cur = self.current_edit(image_id)?.ok_or_else(|| {
            Error::Invalid(tr_s("Bild hat noch keine Bearbeitung", "Photo has no edits yet").into())
        })?;
        let t = now();
        self.conn.execute(
            "INSERT INTO edits (image_id, name, params, is_current, created_at, updated_at)
             VALUES (?1, ?2, ?3, 0, ?4, ?4)",
            params![image_id, name, serde_json::to_string(&cur.params)?, t],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(self.conn.query_row(
            "SELECT id, image_id, name, params, is_current, created_at, updated_at FROM edits WHERE id = ?1",
            [id],
            edit_from_row,
        )?)
    }

    /// Lässt sich die aktuelle Bearbeitung von Foto `id` nicht lesen (beschädigt
    /// oder von einer neueren Version), gelten Standardwerte – und das nächste
    /// Speichern überschriebe sie. Dann kommt sie unverändert in den Schnappschuss
    /// `name` (einmal). `true`, wenn sie unlesbar ist.
    pub fn keep_unreadable(&self, id: i64, name: &str) -> Result<bool> {
        let Some(cur) = self.current_edit(id)? else {
            return Ok(false);
        };
        if serde_json::from_value::<DevelopParams>(cur.params).is_ok() {
            return Ok(false);
        }
        self.snapshot_unsaved(&[id], name)?;
        Ok(true)
    }

    /// Schnappschuss `name` der aktuellen Bearbeitung der Fotos `ids`, bevor jemand
    /// anderes sie ändert (KI-Agenten über MCP). Fotos ohne Bearbeitung und solche,
    /// deren Stand schon in einem Schnappschuss steht, bekommen keinen neuen: Ein
    /// Agent, der hundertmal nachregelt, legt so nicht hundert an. Liefert die Anzahl.
    pub fn snapshot_unsaved(&self, ids: &[i64], name: &str) -> Result<usize> {
        let t = now();
        Ok(self.conn.execute(
            "INSERT INTO edits (image_id, name, params, is_current, created_at, updated_at)
             SELECT e.image_id, ?2, e.params, 0, ?3, ?3 FROM edits e
             WHERE e.is_current = 1 AND e.image_id IN (SELECT value FROM json_each(?1))
               AND NOT EXISTS (SELECT 1 FROM edits s
                               WHERE s.image_id = e.image_id AND s.is_current = 0
                                 AND s.params = e.params)",
            params![serde_json::to_string(ids)?, name, t],
        )?)
    }

    pub fn edits(&self, image_id: i64) -> Result<Vec<Edit>> {
        let mut st = self.conn.prepare(
            "SELECT id, image_id, name, params, is_current, created_at, updated_at
             FROM edits WHERE image_id = ?1 ORDER BY is_current DESC, created_at DESC, id DESC",
        )?;
        let rows = st.query_map([image_id], edit_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Aktuelle Entwicklungsparameter eines Bildes (Standard, wenn unbearbeitet).
    pub fn develop_params(&self, image_id: i64) -> Result<DevelopParams> {
        Ok(self
            .current_edit(image_id)?
            .map(|e| DevelopParams::from_json(&e.params))
            .unwrap_or_default())
    }

    /// Speichert Entwicklungsparameter für ein oder mehrere Bilder und lässt die
    /// Thumbnails neu erzeugen. Standardwerte entfernen die Bearbeitung, damit
    /// „bearbeitet“ im Raster wirklich etwas bedeutet. Snapshots bleiben erhalten.
    pub fn save_develop(&mut self, image_ids: &[i64], params: &DevelopParams) -> Result<()> {
        let t = now();
        self.with_tx(|tx| {
            for id in image_ids {
                Self::write_develop(tx, *id, params, t)?;
            }
            Ok(())
        })
    }

    pub(super) fn write_develop(
        tx: &rusqlite::Transaction,
        id: i64,
        params: &DevelopParams,
        t: i64,
    ) -> Result<()> {
        let p = params.sanitized();
        if p.is_default() {
            let mut del =
                tx.prepare_cached("DELETE FROM edits WHERE image_id = ?1 AND is_current = 1")?;
            del.execute([id])?;
        } else {
            let json = serde_json::to_string(&p)?;
            let mut upd = tx.prepare_cached(
                "UPDATE edits SET params = ?2, updated_at = ?3 WHERE image_id = ?1 AND is_current = 1",
            )?;
            let n = upd.execute(params![id, json, t])?;
            if n == 0 {
                let mut ins = tx.prepare_cached(
                    "INSERT INTO edits (image_id, name, params, is_current, created_at, updated_at)
                     VALUES (?1, 'Aktuell', ?2, 1, ?3, ?3)",
                )?;
                ins.execute(params![id, json, t])?;
            }
        }
        let mut mark = tx.prepare_cached("UPDATE images SET thumb_state = 0 WHERE id = ?1")?;
        mark.execute([id])?;
        Ok(())
    }

    /// Einstellungen eines anderen Fotos auf viele übertragen: je Foto mit dessen
    /// eigenem Stand gemischt, aber in einer einzigen Transaktion. Beim Einfügen auf
    /// tausende Fotos wartete die Oberfläche sonst auf ebenso viele Schreibvorgänge.
    pub fn transfer_develop(
        &mut self,
        image_ids: &[i64],
        source: &DevelopParams,
        groups: lumenkorn_develop::TransferGroups,
    ) -> Result<()> {
        // Alle aktuellen Bearbeitungen in einer Abfrage statt N Einzelabfragen
        let ids_json = serde_json::to_string(image_ids)?;
        let mut existing: std::collections::HashMap<i64, DevelopParams> =
            std::collections::HashMap::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT image_id, params FROM edits
                 WHERE is_current = 1 AND image_id IN (SELECT value FROM json_each(?1))",
            )?;
            let rows = stmt.query_map([&ids_json], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (id, json) = row?;
                // Wie `develop_params`: über `from_json`, das alte Bearbeitungen
                // nachrüstet (z. B. Objektivkorrektur bei Pinselmasken aus)
                let v = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
                existing.insert(id, DevelopParams::from_json(&v));
            }
        }
        let merged: Vec<(i64, DevelopParams)> = image_ids
            .iter()
            .map(|id| {
                let cur = existing.remove(id).unwrap_or_default();
                (*id, cur.transfer_from(source, groups))
            })
            .collect();
        let t = now();
        self.with_tx(|tx| {
            for (id, params) in &merged {
                Self::write_develop(tx, *id, params, t)?;
            }
            Ok(())
        })
    }

    /// Übernimmt einen Snapshot als aktuelle Bearbeitung.
    pub fn restore_snapshot(&mut self, edit_id: i64) -> Result<DevelopParams> {
        let (image_id, json): (i64, String) = self
            .conn
            .query_row(
                "SELECT image_id, params FROM edits WHERE id = ?1",
                [edit_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("Snapshot {edit_id}")))?;
        let p = DevelopParams::from_json(&serde_json::from_str(&json)?);
        self.save_develop(&[image_id], &p)?;
        Ok(p)
    }

    pub fn delete_snapshot(&self, edit_id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let n = tx.execute(
            "DELETE FROM edits WHERE id = ?1 AND is_current = 0",
            [edit_id],
        )?;
        // War es der Schnappschuss „Vor Übernahme ins Original“: Der Verweis darf
        // nicht auf eine später vergebene ID derselben Nummer zeigen
        if n > 0 {
            tx.execute(
                "UPDATE originals SET snapshot_id = NULL WHERE snapshot_id = ?1",
                [edit_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Presets
    // ------------------------------------------------------------------

    /// Alle Presets, alphabetisch.
    pub fn presets(&self) -> Result<Vec<Preset>> {
        let mut st = self
            .conn
            .prepare("SELECT id, name, params, groups, created_at FROM presets")?;
        let rows = st.query_map([], |r| {
            let params: String = r.get(2)?;
            let groups: String = r.get(3)?;
            Ok(Preset {
                id: r.get(0)?,
                name: r.get(1)?,
                params: serde_json::from_str::<serde_json::Value>(&params)
                    .map(|v| DevelopParams::from_json(&v))
                    .unwrap_or_default(),
                groups: serde_json::from_str(&groups).unwrap_or_default(),
                created_at: r.get(4)?,
            })
        })?;
        let mut out: Vec<Preset> = rows.collect::<std::result::Result<_, _>>()?;
        out.sort_by_key(|p| p.name.to_lowercase());
        Ok(out)
    }

    /// Legt ein Preset an. Fotospezifisches (KI-Rauschreduzierung,
    /// KI-Reparaturen, KI-Masken) gehört nie dazu.
    pub fn create_preset(
        &self,
        name: &str,
        params: &DevelopParams,
        groups: TransferGroups,
    ) -> Result<i64> {
        let p = DevelopParams::default().transfer_from(&params.sanitized(), groups);
        self.conn.execute(
            "INSERT INTO presets (name, params, groups, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                name,
                serde_json::to_string(&p)?,
                serde_json::to_string(&groups)?,
                now()
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_preset(&self, id: i64, name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE presets SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub fn delete_preset(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM presets WHERE id = ?1", [id])?;
        Ok(())
    }
}
