//! Personen: erkannte Gesichter speichern, zu Gruppen zusammenfassen,
//! benennen, bestätigen und ablehnen.
//!
//! Jedes Gesicht gehört höchstens einer Person. Personen ohne Namen sind
//! automatisch gebildete Gruppen ähnlicher Gesichter. Neue Gesichter werden
//! mit dem Mittelwert (Zentroid) jeder Person verglichen:
//!
//! 1. ähnlich genug zu einer **benannten** Person → als Vorschlag zuordnen
//!    (`confirmed = 0`; der Nutzer bestätigt oder lehnt ab),
//! 2. sonst ähnlich genug zu einer **unbenannten Gruppe** → dazu,
//! 3. sonst neue Gruppe.
//!
//! Benannte Personen werden über ihre bestätigten Gesichter beschrieben, damit
//! falsche Vorschläge die Person nicht schleichend verändern.

use crate::catalog::{Catalog, now};
use crate::error::{Error, Result};
use lumenkorn_develop::{i18n::tr_s, tr};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Ab dieser Kosinus-Ähnlichkeit zum Zentroid gehört ein Gesicht zu einer Person
/// bzw. Gruppe. Einzige Gruppierungsschwelle; auch die KI-Tests nutzen sie.
pub const GROUP: f32 = 0.5;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: i64,
    /// `None`: unbenannte Gruppe
    pub name: Option<String>,
    pub face_count: i64,
    /// davon nur vorgeschlagen (noch nicht bestätigt)
    pub suggested: i64,
    pub image_count: i64,
    /// Gesicht für das Vorschaubild
    pub cover_face: Option<i64>,
    /// Personengruppe (Familie, Freunde …)
    pub group_id: Option<i64>,
}

/// Eine Gruppe von Personen, z. B. „Familie“.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonGroup {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceInfo {
    pub id: i64,
    pub image_id: i64,
    /// x, y, Breite, Höhe – normiert auf das unbearbeitete Bild
    pub rect: [f64; 4],
    pub score: f64,
    pub person_id: Option<i64>,
    pub person_name: Option<String>,
    pub confirmed: bool,
}

/// Ein neu gefundenes Gesicht.
pub struct NewFace {
    pub rect: [f32; 4],
    pub score: f32,
    /// normiert (Länge 1)
    pub embedding: Vec<f32>,
}

/// Entscheidungen des Nutzers an einem früheren Gesicht, die ein erneutes
/// Erkennen überstehen sollen.
struct KeptFace {
    rect: [f64; 4],
    person: Option<i64>,
    confirmed: bool,
    rejected: Option<i64>,
    hidden: bool,
}

/// Überlappung zweier Rechtecke `[x, y, w, h]` (Schnitt durch Vereinigung).
fn iou(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let inter = w * h;
    let union = a[2] * a[3] + b[2] * b[3] - inter;
    if union > 0.0 { inter / union } else { 0.0 }
}

/// Ordnet jedem neuen Gesicht das überlappendste frühere zu (IoU ≥ 0,5, gierig
/// nach IoU absteigend, jedes frühere höchstens einmal).
fn match_kept_faces(kept: &[KeptFace], faces: &[NewFace]) -> Vec<Option<usize>> {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (k, f) in faces.iter().enumerate() {
        let r = f.rect.map(f64::from);
        for (i, o) in kept.iter().enumerate() {
            let v = iou(&r, &o.rect);
            if v >= 0.5 {
                pairs.push((v, k, i));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = vec![None; faces.len()];
    let mut taken = vec![false; kept.len()];
    for (_, k, i) in pairs {
        if out[k].is_none() && !taken[i] {
            out[k] = Some(i);
            taken[i] = true;
        }
    }
    out
}

/// Bedingung für Gesichter auf Fotos, deren Datei da ist (Alias `f`). Fehlende
/// Fotos sind wenige; die Liste kommt einmal je Abfrage aus `images_missing`.
const ON_PRESENT_PHOTO: &str = "f.image_id NOT IN (SELECT id FROM images WHERE missing = 1)";

/// Spalten für [`face_from_row`]; Bedingung und Sortierung hängt der Aufrufer an.
const FACE_SELECT: &str =
    "SELECT f.id, f.image_id, f.x, f.y, f.w, f.h, f.score, f.person_id, p.name, f.confirmed
     FROM faces f LEFT JOIN persons p ON p.id = f.person_id";

fn face_from_row(r: &rusqlite::Row) -> rusqlite::Result<FaceInfo> {
    Ok(FaceInfo {
        id: r.get(0)?,
        image_id: r.get(1)?,
        rect: [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?],
        score: r.get(6)?,
        person_id: r.get(7)?,
        person_name: r.get(8)?,
        confirmed: r.get(9)?,
    })
}

/// Name ohne Leerraum am Rand; leer ist ungültig.
fn person_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid(
            tr_s("Bitte einen Namen eingeben", "Please enter a name").into(),
        ));
    }
    Ok(name)
}

fn group_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid(
            tr_s(
                "Bitte einen Namen für die Gruppe eingeben",
                "Please enter a group name",
            )
            .into(),
        ));
    }
    Ok(name)
}

fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn from_blob(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn normalized(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter().map(|x| x / n).collect()
}

#[derive(Default, PartialEq, Debug)]
struct Cluster {
    named: bool,
    /// Summe aller Gesichter bzw. nur der bestätigten (benannte Personen)
    sum: Vec<f32>,
    count: usize,
    confirmed_sum: Vec<f32>,
    confirmed: usize,
    /// Normierter Zentroid, bei jedem `add` aktualisiert – beim Zuordnen wird
    /// er für jede Gruppe gebraucht, Neuberechnen wäre O(Gesichter × Gruppen).
    cent: Vec<f32>,
}

impl Cluster {
    fn accumulate(&mut self, e: &[f32], confirmed: bool) {
        if self.sum.is_empty() {
            self.sum = vec![0.0; e.len()];
            self.confirmed_sum = vec![0.0; e.len()];
        } else if self.sum.len() != e.len() {
            // Embeddings unterschiedlicher Modelle (SFace 128 vs. AuraFace 512) nie mischen
            return;
        }
        for (s, x) in self.sum.iter_mut().zip(e) {
            *s += x;
        }
        self.count += 1;
        if confirmed {
            for (s, x) in self.confirmed_sum.iter_mut().zip(e) {
                *s += x;
            }
            self.confirmed += 1;
        }
    }

    fn finish(&mut self) {
        self.cent = self.centroid().unwrap_or_default();
    }

    fn add(&mut self, e: &[f32], confirmed: bool) {
        self.accumulate(e, confirmed);
        self.finish();
    }

    fn centroid(&self) -> Option<Vec<f32>> {
        if self.named && self.confirmed > 0 {
            Some(normalized(&self.confirmed_sum))
        } else if self.count > 0 {
            Some(normalized(&self.sum))
        } else {
            None
        }
    }
}

/// Zentroide aller Personen und Gruppen, im Speicher gehalten.
#[derive(Default)]
pub struct PeopleIndex {
    clusters: HashMap<i64, Cluster>,
    /// Stand des Katalogs beim Aufbau (`Catalog::people_gen`)
    generation: u64,
    /// Personen, deren Zentroid nicht mehr exakt einem Neuaufbau entspricht:
    /// `save_faces` ergänzt nur (ohne entfernte Gesichter abzuziehen, in anderer
    /// Reihenfolge). Vor dem Vorschlagen (`suggest_for`) werden sie aus dem
    /// Katalog neu gelesen – Ergebnis wie mit frisch aufgebautem Index.
    stale: HashSet<i64>,
}

impl PeopleIndex {
    /// Beste Person: zuerst benannte, dann Gruppen; `None` unter der Schwelle.
    fn best(&self, e: &[f32], exclude: &[i64]) -> Option<i64> {
        let mut best: [(Option<i64>, f32); 2] = [(None, GROUP), (None, GROUP)];
        for (id, c) in &self.clusters {
            if exclude.contains(id) {
                continue;
            }
            if c.cent.is_empty() {
                continue;
            }
            let s = cosine(e, &c.cent);
            let slot = &mut best[usize::from(!c.named)];
            if s >= slot.1 {
                *slot = (Some(*id), s);
            }
        }
        best[0].0.or(best[1].0)
    }

    fn add(&mut self, person: i64, named: bool, e: &[f32], confirmed: bool) {
        let c = self.clusters.entry(person).or_default();
        c.named |= named;
        c.add(e, confirmed);
    }

    /// Wie [`add`], aber ohne sofortiges Normieren des Zentroids (für Massenaufbau
    /// mit anschließendem [`finalize`]).
    fn add_bulk(&mut self, person: i64, named: bool, e: &[f32], confirmed: bool) {
        let c = self.clusters.entry(person).or_default();
        c.named |= named;
        c.accumulate(e, confirmed);
    }

    fn finalize(&mut self) {
        for c in self.clusters.values_mut() {
            c.finish();
        }
    }
}

impl Catalog {
    // --- Analyse -------------------------------------------------------------

    /// Bilder, deren Gesichter noch gesucht werden müssen.
    pub fn pending_faces(&self, limit: usize) -> Result<Vec<i64>> {
        let mut st = self.conn.prepare(
            "SELECT id FROM images WHERE face_state = 0 AND thumb_state = 1 AND missing = 0
             ORDER BY id LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// (analysiert, gesamt, Gesichter) – nur Fotos, deren Datei da ist
    pub fn face_counts(&self) -> Result<(i64, i64, i64)> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT COALESCE(SUM(face_state != 0), 0), COUNT(*),
                        (SELECT COUNT(*) FROM faces f WHERE f.hidden = 0 AND {ON_PRESENT_PHOTO})
                 FROM images WHERE missing = 0"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
    }

    pub fn set_faces_failed(&self, image_id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE images SET face_state = 2 WHERE id = ?1", [image_id])?;
        Ok(())
    }

    /// Zentroide aus dem Katalog aufbauen (einmal; danach laufend ergänzt).
    /// Je Person in Reihenfolge der Gesichts-IDs – wie `refresh_clusters`, damit
    /// die Summen bitgleich sind. (Liest die Tabelle zudem am Stück: 75 statt
    /// 165 ms über den Index `faces_visible`.)
    pub fn people_index(&self) -> Result<PeopleIndex> {
        let mut idx = PeopleIndex {
            generation: self.people_gen.get(),
            ..Default::default()
        };
        let mut st = self.conn.prepare(
            "SELECT f.person_id, p.name IS NOT NULL, f.embedding, f.confirmed
             FROM faces f JOIN persons p ON p.id = f.person_id WHERE f.hidden = 0
             ORDER BY f.id",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, Vec<u8>>(2)?,
                r.get::<_, bool>(3)?,
            ))
        })?;
        for row in rows {
            let (pid, named, blob, confirmed) = row?;
            idx.add_bulk(pid, named, &from_blob(&blob), confirmed);
        }
        idx.finalize();
        Ok(idx)
    }

    /// Zentroide einzelner Personen (und aller veralteten) aus dem Katalog neu
    /// lesen; Personen ohne sichtbare Gesichter fallen heraus – wie beim
    /// Neuaufbau, aber ohne alle Embeddings zu lesen (~100 ms bei 50 000).
    fn refresh_clusters(&self, idx: &mut PeopleIndex, persons: &[i64]) -> Result<()> {
        let mut ids: Vec<i64> = idx.stale.drain().chain(persons.iter().copied()).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut st = self.conn.prepare_cached(
            "SELECT p.name IS NOT NULL, f.embedding, f.confirmed
             FROM faces f JOIN persons p ON p.id = f.person_id
             WHERE f.person_id = ?1 AND f.hidden = 0 ORDER BY f.id",
        )?;
        for pid in ids {
            idx.clusters.remove(&pid);
            let rows = st.query_map([pid], |r| {
                Ok((
                    r.get::<_, bool>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            })?;
            for row in rows {
                let (named, blob, confirmed) = row?;
                idx.add(pid, named, &from_blob(&blob), confirmed);
            }
        }
        Ok(())
    }

    /// Übergebenen Index weiterverwenden, wenn er zum Katalog passt, sonst neu
    /// aufbauen. Er wird dabei entnommen: Bricht die Änderung mit einem Fehler
    /// ab, bleibt `cache` leer und wird beim nächsten Mal neu aufgebaut.
    fn take_index(&self, cache: &mut Option<PeopleIndex>) -> Result<PeopleIndex> {
        match cache.take() {
            Some(i) if self.people_index_current(&i) => Ok(i),
            _ => self.people_index(),
        }
    }

    /// Nach einer Änderung, deren betroffene Personen per `refresh_clusters`
    /// nachgeführt wurden: Index gilt wieder als aktuell.
    fn put_index(&self, cache: &mut Option<PeopleIndex>, mut idx: PeopleIndex) {
        idx.generation = self.people_gen.get();
        *cache = Some(idx);
    }

    /// Passt ein Index noch zum Katalog? Sonst neu aufbauen: Er könnte auf
    /// gelöschte Gruppen verweisen (Fremdschlüsselfehler beim Speichern).
    pub fn people_index_current(&self, idx: &PeopleIndex) -> bool {
        idx.generation == self.people_gen.get()
    }

    /// Index ungültig machen (z. B. nach einem Fehler mitten im Speichern).
    pub(crate) fn invalidate_people_index(&self) {
        self.people_gen.set(self.people_gen.get() + 1);
    }

    /// Speichert die Gesichter eines Bildes (ersetzt frühere) und ordnet sie
    /// Personen bzw. Gruppen zu. Liefert die neuen Gesichts-IDs.
    pub fn save_faces(
        &mut self,
        image_id: i64,
        faces: &[NewFace],
        index: &mut PeopleIndex,
    ) -> Result<Vec<i64>> {
        let (ids, old) = self.with_tx(|tx| {
            // Nur Gruppen der ersetzten Gesichter können dadurch leer werden
            let old: Vec<i64> = tx
                .prepare_cached(
                    "SELECT DISTINCT person_id FROM faces WHERE image_id = ?1 AND person_id IS NOT NULL",
                )?
                .query_map([image_id], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            index.stale.extend(&old);
            // Entscheidungen des Nutzers (bestätigte Person, ausgeblendet,
            // „nicht diese Person“) merken; Rechtecke sind normiert, also auch
            // bei geänderter Bildgröße vergleichbar.
            let kept: Vec<KeptFace> = tx
                .prepare_cached(
                    "SELECT x, y, w, h, person_id, confirmed, rejected_person, hidden
                     FROM faces WHERE image_id = ?1
                       AND (hidden = 1 OR rejected_person IS NOT NULL
                            OR (confirmed = 1 AND person_id IS NOT NULL))",
                )?
                .query_map([image_id], |r| {
                    Ok(KeptFace {
                        rect: [r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?],
                        person: r.get(4)?,
                        confirmed: r.get::<_, i64>(5)? != 0,
                        rejected: r.get(6)?,
                        hidden: r.get::<_, i64>(7)? != 0,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?;
            let inherited = match_kept_faces(&kept, faces);
            tx.execute("DELETE FROM faces WHERE image_id = ?1", [image_id])?;
            let mut ids = Vec::with_capacity(faces.len());
            // Eine Person erscheint höchstens einmal pro Foto
            let mut used: Vec<i64> = Vec::new();
            let mut assigned: Vec<Option<i64>> = vec![None; faces.len()];
            let mut locked = vec![false; faces.len()];
            // Bestätigte Zuordnungen stehen fest und zählen in den Gruppen mit
            for (k, f) in faces.iter().enumerate() {
                let Some(old) = inherited[k].map(|i| &kept[i]) else {
                    continue;
                };
                if let (true, Some(p)) = (old.confirmed && !old.hidden, old.person) {
                    if used.contains(&p) {
                        continue;
                    }
                    used.push(p);
                    assigned[k] = Some(p);
                    locked[k] = true;
                    index.stale.insert(p);
                    let named = index.clusters.get(&p).is_some_and(|c| c.named);
                    index.add(p, named, &f.embedding, true);
                }
            }
            // Sicherste Gesichter zuerst zuordnen
            let mut order: Vec<usize> = (0..faces.len()).collect();
            order.sort_by(|a, b| faces[*b].score.total_cmp(&faces[*a].score));
            for &k in &order {
                let f = &faces[k];
                let old = inherited[k].map(|i| &kept[i]);
                // Ausgeblendete Gesichter und schon bestätigte bleiben, wie sie sind
                if assigned[k].is_some() || old.is_some_and(|o| o.hidden) {
                    continue;
                }
                let mut exclude = used.clone();
                exclude.extend(old.and_then(|o| o.rejected));
                let person = match index.best(&f.embedding, &exclude) {
                    Some(p) => p,
                    None => {
                        tx.execute(
                            "INSERT INTO persons (name, created_at) VALUES (NULL, ?1)",
                            [now()],
                        )?;
                        tx.last_insert_rowid()
                    }
                };
                used.push(person);
                assigned[k] = Some(person);
                index.stale.insert(person);
                let named = index.clusters.get(&person).is_some_and(|c| c.named);
                index.add(person, named, &f.embedding, false);
            }
            for (k, f) in faces.iter().enumerate() {
                let old = inherited[k].map(|i| &kept[i]);
                let confirmed = locked[k];
                tx.execute(
                    // ID über allen je vergebenen (siehe Migration v10)
                    "INSERT INTO faces (id, image_id, x, y, w, h, score, embedding, person_id,
                                        confirmed, rejected_person, hidden)
                     VALUES (MAX(COALESCE((SELECT MAX(id) FROM faces), 0),
                                 COALESCE((SELECT v FROM face_id_floor), 0)) + 1,
                             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        image_id,
                        f.rect[0] as f64,
                        f.rect[1] as f64,
                        f.rect[2] as f64,
                        f.rect[3] as f64,
                        f.score as f64,
                        to_blob(&f.embedding),
                        assigned[k],
                        confirmed,
                        old.and_then(|o| o.rejected),
                        old.is_some_and(|o| o.hidden)
                    ],
                )?;
                ids.push(tx.last_insert_rowid());
            }
            tx.execute("UPDATE images SET face_state = 1 WHERE id = ?1", [image_id])?;
            Ok((ids, old))
        })?;
        self.drop_empty_groups(Some(&old))?;
        Ok(ids)
    }

    // --- Abfragen ------------------------------------------------------------

    /// Benannte Personen (alphabetisch), dann Gruppen (größte zuerst). Gesichter
    /// auf Fotos, deren Datei fehlt, zählen nicht; wer nur auf solchen zu sehen
    /// ist, fehlt in der Liste.
    pub fn list_people(&self) -> Result<Vec<Person>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT p.id, p.name,
                    COUNT(f.id), COALESCE(SUM(f.confirmed = 0), 0), COUNT(DISTINCT f.image_id),
                    (SELECT f.id FROM faces f WHERE f.person_id = p.id AND f.hidden = 0
                       AND {ON_PRESENT_PHOTO}
                     ORDER BY f.confirmed DESC, f.w * f.h * f.score DESC LIMIT 1),
                    p.group_id
             FROM persons p JOIN faces f ON f.person_id = p.id AND f.hidden = 0
             WHERE {ON_PRESENT_PHOTO}
             GROUP BY p.id
             ORDER BY p.name IS NULL, p.name COLLATE NOCASE, COUNT(f.id) DESC"
        ))?;
        let rows = st.query_map([], |r| {
            Ok(Person {
                id: r.get(0)?,
                name: r.get(1)?,
                face_count: r.get(2)?,
                suggested: r.get(3)?,
                image_count: r.get(4)?,
                cover_face: r.get(5)?,
                group_id: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn faces_where(&self, cond: &str, arg: i64) -> Result<Vec<FaceInfo>> {
        let mut st = self.conn.prepare(&format!(
            "{FACE_SELECT} WHERE f.hidden = 0 AND {cond}
             ORDER BY f.confirmed DESC, f.image_id, f.x"
        ))?;
        let rows = st.query_map([arg], face_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn face(&self, face_id: i64) -> Result<FaceInfo> {
        // auch ausgeblendete Gesichter (für Vorschaubilder)
        let mut st = self
            .conn
            .prepare(&format!("{FACE_SELECT} WHERE f.id = ?1"))?;
        st.query_row([face_id], face_from_row)
            .optional()?
            .ok_or_else(|| Error::NotFound(tr!("Gesicht {face_id}", "Face {face_id}")))
    }

    /// Alle Fotos erneut analysieren lassen. Benannte Personen bleiben; ihre
    /// Gesichter werden beim erneuten Durchlauf wieder vorgeschlagen.
    pub fn reset_faces(&self) -> Result<()> {
        self.conn.execute("UPDATE images SET face_state = 0", [])?;
        Ok(())
    }

    pub fn image_faces(&self, image_id: i64) -> Result<Vec<FaceInfo>> {
        self.faces_where("f.image_id = ?1", image_id)
    }

    /// Gesichter einer Person (ohne die auf Fotos, deren Datei fehlt)
    pub fn person_faces(&self, person_id: i64) -> Result<Vec<FaceInfo>> {
        self.faces_where(
            &format!("f.person_id = ?1 AND {ON_PRESENT_PHOTO}"),
            person_id,
        )
    }

    /// Sichtbare Gesichter mehrerer Fotos (für Änderungen an einer Auswahl).
    pub fn faces_of_images(&self, image_ids: &[i64]) -> Result<Vec<FaceInfo>> {
        let ids = serde_json::to_string(image_ids)?;
        let mut st = self.conn.prepare(&format!(
            "{FACE_SELECT} WHERE f.hidden = 0 AND f.image_id IN (SELECT value FROM json_each(?1))
             ORDER BY f.image_id, f.x"
        ))?;
        let rows = st.query_map([ids], face_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Mehrere Gesichter auf einmal ändern: mit `name` dieser Person zuordnen
    /// (bestätigt; neu angelegt, falls es sie nicht gibt), ohne `name` die
    /// Zuordnung lösen und der bisherigen Person nicht wieder vorschlagen.
    /// Liefert die Ziel-Person. `index`: zwischengespeicherter Personen-Index
    /// (wird weiterverwendet und nachgeführt statt je Klick neu aufgebaut).
    pub fn reassign_faces(
        &mut self,
        face_ids: &[i64],
        name: Option<&str>,
        index: &mut Option<PeopleIndex>,
    ) -> Result<Option<i64>> {
        if face_ids.is_empty() {
            return Ok(None);
        }
        let ids = serde_json::to_string(face_ids)?;
        let person = match name.map(person_name).transpose()? {
            Some(name) => Some(match self.person_by_name(name)? {
                Some(id) => id,
                None => {
                    self.conn.execute(
                        "INSERT INTO persons (name, created_at) VALUES (?1, ?2)",
                        params![name, now()],
                    )?;
                    self.conn.last_insert_rowid()
                }
            }),
            None => None,
        };
        let mut idx = self.take_index(index)?;
        let old = self.with_tx(|tx| {
            // Bisherige Personen: können leer werden, ihre Zentroide ändern sich
            let old: Vec<i64> = tx
                .prepare(
                    "SELECT DISTINCT person_id FROM faces
                     WHERE id IN (SELECT value FROM json_each(?1)) AND person_id IS NOT NULL",
                )?
                .query_map([&ids], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            match person {
                Some(p) => tx.execute(
                    "UPDATE faces SET person_id = ?2, confirmed = 1, rejected_person = NULL, hidden = 0
                     WHERE id IN (SELECT value FROM json_each(?1))",
                    params![ids, p],
                )?,
                None => tx.execute(
                    "UPDATE faces SET rejected_person = person_id, person_id = NULL, confirmed = 0
                     WHERE id IN (SELECT value FROM json_each(?1)) AND person_id IS NOT NULL",
                    params![ids],
                )?,
            };
            Ok(old)
        })?;
        self.invalidate_people_index();
        self.drop_empty_groups(Some(&old))?;
        self.refresh_clusters(&mut idx, &[&old[..], person.as_slice()].concat())?;
        if let Some(p) = person {
            self.suggest_for(p, &mut idx)?;
        }
        self.put_index(index, idx);
        Ok(person)
    }

    // --- Bearbeiten ------------------------------------------------------------

    pub(crate) fn person_by_name(&self, name: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM persons WHERE name = ?1 COLLATE NOCASE",
                [name],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Unbenannte Gruppen ohne sichtbare Gesichter löschen. `candidates`: nur
    /// diese prüfen – Gruppen, denen gerade Gesichter genommen wurden. Alle zu
    /// prüfen kostete bei 8 000 Gruppen 10–16 ms, nach jedem analysierten Foto.
    /// `None`: alle (nach dem Entfernen eines Quellordners).
    pub(crate) fn drop_empty_groups(&self, candidates: Option<&[i64]>) -> Result<()> {
        let n = match candidates {
            Some(ids) => {
                let mut st = self.conn.prepare_cached(
                    "DELETE FROM persons WHERE id = ?1 AND name IS NULL AND NOT EXISTS
                       (SELECT 1 FROM faces f WHERE f.person_id = ?1 AND f.hidden = 0)",
                )?;
                let mut n = 0;
                for id in ids {
                    n += st.execute([id])?;
                }
                n
            }
            None => self.conn.execute(
                "DELETE FROM persons WHERE name IS NULL AND NOT EXISTS
                   (SELECT 1 FROM faces f WHERE f.person_id = persons.id AND f.hidden = 0)",
                [],
            )?,
        };
        if n > 0 {
            self.invalidate_people_index();
        }
        Ok(())
    }

    /// Person bzw. Gruppe benennen. Gibt es den Namen schon, werden beide
    /// zusammengeführt. Die Gesichter gelten danach als bestätigt.
    /// Liefert die ID der (ggf. zusammengeführten) Person. `index` wie bei
    /// [`Catalog::reassign_faces`].
    pub fn name_person(
        &mut self,
        person_id: i64,
        name: &str,
        index: &mut Option<PeopleIndex>,
    ) -> Result<i64> {
        let name = person_name(name)?;
        let mut idx = self.take_index(index)?;
        self.invalidate_people_index();
        let existing = self.person_by_name(name)?.filter(|id| *id != person_id);
        // Eine Gruppe benennen bestätigt ihre Gesichter. Eine schon benannte
        // Person nur umbenennen (z. B. „Max“ → „Max Mustermann“) lässt offene
        // Vorschläge offen – sie sind weiterhin zu prüfen.
        let had_name: bool = self.conn.query_row(
            "SELECT name IS NOT NULL FROM persons WHERE id = ?1",
            [person_id],
            |r| r.get(0),
        )?;
        let confirm = if had_name { "confirmed" } else { "1" };
        let target = self.with_tx(|tx| match existing {
            Some(other) => {
                tx.execute(
                    &format!("UPDATE faces SET person_id = ?1, confirmed = {confirm} WHERE person_id = ?2"),
                    params![other, person_id],
                )?;
                // Die Gruppe bleibt erhalten, falls nur die zusammengeführte eine hatte
                tx.execute(
                    "UPDATE persons SET group_id = COALESCE(group_id,
                        (SELECT group_id FROM persons WHERE id = ?2)) WHERE id = ?1",
                    params![other, person_id],
                )?;
                tx.execute("DELETE FROM persons WHERE id = ?1", [person_id])?;
                Ok(other)
            }
            None => {
                tx.execute(
                    "UPDATE persons SET name = ?2 WHERE id = ?1",
                    params![person_id, name],
                )?;
                tx.execute(
                    &format!("UPDATE faces SET confirmed = {confirm} WHERE person_id = ?1"),
                    [person_id],
                )?;
                Ok(person_id)
            }
        })?;
        self.refresh_clusters(&mut idx, &[person_id, target])?;
        self.suggest_for(target, &mut idx)?;
        self.put_index(index, idx);
        Ok(target)
    }

    /// Ein einzelnes Gesicht einer Person zuordnen (neu angelegt, falls nötig).
    /// `index` wie bei [`Catalog::reassign_faces`].
    pub fn assign_face(
        &mut self,
        face_id: i64,
        name: &str,
        index: &mut Option<PeopleIndex>,
    ) -> Result<i64> {
        // Mit Namen liefert `reassign_faces` immer die Ziel-Person
        Ok(self
            .reassign_faces(&[face_id], Some(name), index)?
            .expect("Ziel-Person bei angegebenem Namen"))
    }

    /// Mehrere vorgeschlagene Gesichter auf einmal bestätigen (nur solche,
    /// die einer Person zugeordnet sind). Liefert die Anzahl.
    pub fn confirm_faces(&self, face_ids: &[i64]) -> Result<usize> {
        let ids = serde_json::to_string(face_ids)?;
        Ok(self.conn.execute(
            "UPDATE faces SET confirmed = 1
             WHERE id IN (SELECT value FROM json_each(?1)) AND person_id IS NOT NULL AND confirmed = 0",
            [ids],
        )?)
    }

    pub fn confirm_face(&self, face_id: i64) -> Result<()> {
        self.confirm_faces(&[face_id])?;
        Ok(())
    }

    /// „Nicht diese Person“: Zuordnung lösen und nicht erneut vorschlagen.
    pub fn reject_face(&self, face_id: i64) -> Result<()> {
        let old = self.face_person(face_id)?;
        self.conn.execute(
            "UPDATE faces SET rejected_person = person_id, person_id = NULL, confirmed = 0
             WHERE id = ?1 AND person_id IS NOT NULL",
            [face_id],
        )?;
        crate::catalog::flush_search(&self.conn)?;
        self.drop_empty_groups(Some(old.as_slice()))?;
        Ok(())
    }

    /// Gesicht ausblenden (kein Gesicht, unwichtig).
    pub fn hide_face(&self, face_id: i64) -> Result<()> {
        let old = self.face_person(face_id)?;
        self.conn.execute(
            "UPDATE faces SET hidden = 1, person_id = NULL, confirmed = 0 WHERE id = ?1",
            [face_id],
        )?;
        crate::catalog::flush_search(&self.conn)?;
        self.drop_empty_groups(Some(old.as_slice()))?;
        Ok(())
    }

    /// Bisherige Person eines Gesichts (Kandidat für `drop_empty_groups`).
    fn face_person(&self, face_id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT person_id FROM faces WHERE id = ?1",
                [face_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    // --- Personengruppen ------------------------------------------------------

    /// Alle Gruppen, alphabetisch.
    pub fn person_groups(&self) -> Result<Vec<PersonGroup>> {
        let mut st = self
            .conn
            .prepare("SELECT id, name FROM person_groups ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], |r| {
            Ok(PersonGroup {
                id: r.get(0)?,
                name: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Legt eine Gruppe an – gibt es den Namen schon, wird diese geliefert.
    pub fn create_person_group(&self, name: &str) -> Result<i64> {
        let name = group_name(name)?;
        self.conn.execute(
            "INSERT INTO person_groups (name, created_at) VALUES (?1, ?2)
             ON CONFLICT(name) DO NOTHING",
            params![name, now()],
        )?;
        Ok(self.conn.query_row(
            "SELECT id FROM person_groups WHERE name = ?1",
            [name],
            |r| r.get(0),
        )?)
    }

    /// Benennt eine Gruppe um; gibt es den Namen schon, werden beide
    /// zusammengelegt. Liefert die ID der Gruppe danach.
    pub fn rename_person_group(&self, id: i64, name: &str) -> Result<i64> {
        let name = group_name(name)?;
        let other: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM person_groups WHERE name = ?1 AND id != ?2",
                params![name, id],
                |r| r.get(0),
            )
            .optional()?;
        match other {
            Some(o) => {
                let tx = self.conn.unchecked_transaction()?;
                tx.execute(
                    "UPDATE persons SET group_id = ?1 WHERE group_id = ?2",
                    params![o, id],
                )?;
                tx.execute("DELETE FROM person_groups WHERE id = ?1", [id])?;
                tx.commit()?;
                Ok(o)
            }
            None => {
                self.conn.execute(
                    "UPDATE person_groups SET name = ?2 WHERE id = ?1",
                    params![id, name],
                )?;
                Ok(id)
            }
        }
    }

    /// Löscht eine Gruppe; ihre Personen bleiben (ohne Gruppe).
    pub fn delete_person_group(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE persons SET group_id = NULL WHERE group_id = ?1",
            [id],
        )?;
        tx.execute("DELETE FROM person_groups WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Ordnet Personen einer Gruppe zu (`None`: aus der Gruppe nehmen).
    /// Eine Anweisung statt einer je Person – jede einzelne wäre sonst eine
    /// eigene Transaktion mit Schreibvorgang auf der Platte.
    pub fn set_person_group(&self, person_ids: &[i64], group: Option<i64>) -> Result<()> {
        if person_ids.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE persons SET group_id = ?2 WHERE id IN (SELECT value FROM json_each(?1))",
            params![serde_json::to_string(person_ids)?, group],
        )?;
        Ok(())
    }

    /// Person löschen – die Gesichter bleiben, sind aber keiner Person mehr zugeordnet.
    pub fn delete_person(&self, person_id: i64) -> Result<()> {
        self.invalidate_people_index();
        self.conn.execute(
            "UPDATE faces SET person_id = NULL, confirmed = 0 WHERE person_id = ?1",
            [person_id],
        )?;
        self.conn
            .execute("DELETE FROM persons WHERE id = ?1", [person_id])?;
        crate::catalog::flush_search(&self.conn)?;
        Ok(())
    }

    /// Nach dem Benennen: ähnliche unbenannte Gruppen und lose Gesichter als
    /// Vorschläge zur Person holen. Abgelehnte Gesichter bleiben außen vor.
    /// `idx` muss aktuell sein (betroffene Personen per `refresh_clusters`
    /// nachgeführt) und wird hier wieder nachgeführt.
    fn suggest_for(&mut self, person: i64, idx: &mut PeopleIndex) -> Result<()> {
        // Veraltete Zentroide (aus `save_faces`) zuerst exakt neu lesen
        self.refresh_clusters(idx, &[])?;
        let Some(target) = idx.clusters.get(&person).and_then(Cluster::centroid) else {
            return Ok(());
        };
        let groups: Vec<i64> = idx
            .clusters
            .iter()
            .filter(|(id, c)| **id != person && !c.named)
            .filter(|(_, c)| !c.cent.is_empty() && cosine(&c.cent, &target) >= GROUP)
            .map(|(id, _)| *id)
            .collect();
        let loose: Vec<i64> = {
            let mut st = self.conn.prepare(
                "SELECT id, embedding FROM faces
                 WHERE person_id IS NULL AND hidden = 0 AND COALESCE(rejected_person, -1) != ?1",
            )?;
            let rows = st.query_map([person], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            let mut v = Vec::new();
            for row in rows {
                let (id, blob) = row?;
                if cosine(&from_blob(&blob), &target) >= GROUP {
                    v.push(id);
                }
            }
            v
        };
        self.with_tx(|tx| {
            for g in &groups {
                tx.execute(
                    "UPDATE faces SET person_id = ?1, confirmed = 0
                     WHERE person_id = ?2 AND COALESCE(rejected_person, -1) != ?1
                       AND image_id NOT IN (SELECT image_id FROM faces WHERE person_id = ?1)",
                    params![person, g],
                )?;
            }
            for f in &loose {
                tx.execute(
                    "UPDATE faces SET person_id = ?1, confirmed = 0 WHERE id = ?2
                       AND image_id NOT IN (SELECT image_id FROM faces WHERE person_id = ?1)",
                    params![person, f],
                )?;
            }
            Ok(())
        })?;
        self.drop_empty_groups(Some(&groups))?;
        self.refresh_clusters(idx, &[&groups[..], &[person]].concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ImageQuery, Scope};

    /// Einheitsvektor nahe an einer „Identität“ `k` mit kleiner Abweichung.
    fn face(k: usize, jitter: f32) -> Vec<f32> {
        let mut v = vec![0.0; 16];
        v[k] = 1.0;
        v[(k + 7) % 16] = jitter;
        normalized(&v)
    }

    fn catalog_with_images(n: usize) -> (Catalog, Vec<i64>) {
        let mut cat = Catalog::open_in_memory().unwrap();
        let ids = crate::catalog::tests_support::insert_dummy_images(&mut cat, n);
        (cat, ids)
    }

    fn add(cat: &mut Catalog, idx: &mut PeopleIndex, image: i64, e: Vec<f32>) -> i64 {
        cat.save_faces(
            image,
            &[NewFace {
                rect: [0.1, 0.1, 0.2, 0.2],
                score: 0.9,
                embedding: e,
            }],
            idx,
        )
        .unwrap()[0]
    }

    #[test]
    fn groups_names_suggests_and_filters() {
        let (mut cat, imgs) = catalog_with_images(5);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        // Anna (Identität 0) auf drei Fotos, Ben (Identität 1) auf einem
        let a1 = add(&mut cat, &mut idx, imgs[0], face(0, 0.1));
        let _a2 = add(&mut cat, &mut idx, imgs[1], face(0, 0.2));
        let b1 = add(&mut cat, &mut idx, imgs[2], face(1, 0.1));
        let people = cat.list_people().unwrap();
        assert_eq!(people.len(), 2, "zwei Gruppen: {people:?}");
        let anna_group = cat.image_faces(imgs[0]).unwrap()[0].person_id.unwrap();
        assert_eq!(
            people
                .iter()
                .find(|p| p.id == anna_group)
                .unwrap()
                .face_count,
            2
        );

        // Benennen bestätigt die Gruppe
        let anna = cat.name_person(anna_group, "Anna", &mut c).unwrap();
        assert!(cat.person_faces(anna).unwrap().iter().all(|f| f.confirmed));

        // Neues Foto von Anna wird ihr vorgeschlagen (nicht bestätigt)
        let mut idx = cat.people_index().unwrap();
        let a3 = add(&mut cat, &mut idx, imgs[3], face(0, 0.15));
        let f3 = &cat.image_faces(imgs[3]).unwrap()[0];
        assert_eq!(f3.person_name.as_deref(), Some("Anna"));
        assert!(!f3.confirmed);

        // Ablehnen löst die Zuordnung und schlägt sie nicht erneut vor
        cat.reject_face(a3).unwrap();
        assert!(cat.image_faces(imgs[3]).unwrap()[0].person_id.is_none());
        cat.name_person(anna, "Anna", &mut c).unwrap();
        assert!(cat.image_faces(imgs[3]).unwrap()[0].person_id.is_none());

        // Einzelnes Gesicht von Hand zuordnen; gleicher Name führt zusammen
        cat.assign_face(b1, "Ben", &mut c).unwrap();
        let ben = cat.image_faces(imgs[2]).unwrap()[0].person_id.unwrap();
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[4], face(5, 0.0));
        let g = cat.image_faces(imgs[4]).unwrap()[0].person_id.unwrap();
        assert_eq!(
            cat.name_person(g, "ben", &mut c).unwrap(),
            ben,
            "Name ohne Groß/klein → zusammengeführt"
        );

        // Filter und Suche
        let anna_imgs = cat
            .query_images(&ImageQuery::new(Scope::Person { id: anna }))
            .unwrap();
        assert_eq!(anna_imgs.len(), 2);
        let mut q = ImageQuery::new(Scope::All);
        q.search = Some("anna".into());
        assert_eq!(cat.query_images(&q).unwrap().len(), 2);

        // Ausblenden und Löschen
        cat.hide_face(a1).unwrap();
        assert_eq!(
            cat.query_images(&ImageQuery::new(Scope::Person { id: anna }))
                .unwrap()
                .len(),
            1
        );
        cat.delete_person(ben).unwrap();
        assert!(cat.list_people().unwrap().iter().all(|p| p.id != ben));
        let (done, total, faces) = cat.face_counts().unwrap();
        assert_eq!((done, total), (5, 5));
        assert_eq!(faces, 4);
    }

    /// Gesichter auf Fotos, deren Datei fehlt (von außen gelöscht), zeigt die
    /// Personenansicht nicht mehr – auch nicht als Titelbild einer Person
    #[test]
    fn faces_of_missing_photos_are_not_listed() {
        let (mut cat, imgs) = catalog_with_images(3);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[0], face(0, 0.1));
        add(&mut cat, &mut idx, imgs[1], face(0, 0.2));
        add(&mut cat, &mut idx, imgs[2], face(1, 0.1));
        let group = cat.image_faces(imgs[0]).unwrap()[0].person_id.unwrap();
        let anna = cat.name_person(group, "Anna", &mut c).unwrap();
        let ben = cat.image_faces(imgs[2]).unwrap()[0].person_id.unwrap();
        assert_eq!(cat.list_people().unwrap().len(), 2);

        // Ein Foto von Anna und das einzige von Ben fehlen
        cat.with_tx(|tx| {
            Catalog::set_missing(tx, imgs[1], true)?;
            Catalog::set_missing(tx, imgs[2], true)
        })
        .unwrap();
        let people = cat.list_people().unwrap();
        assert_eq!(
            people
                .iter()
                .map(|p| (p.id, p.face_count, p.image_count))
                .collect::<Vec<_>>(),
            [(anna, 1, 1)]
        );
        let cover = people[0].cover_face.unwrap();
        assert_eq!(cat.face(cover).unwrap().image_id, imgs[0]);
        assert_eq!(cat.person_faces(anna).unwrap().len(), 1);
        assert!(cat.person_faces(ben).unwrap().is_empty());
        assert_eq!(cat.face_counts().unwrap(), (1, 1, 1));
    }

    fn nf(rect: [f32; 4], e: Vec<f32>) -> NewFace {
        NewFace {
            rect,
            score: 0.9,
            embedding: e,
        }
    }

    /// Bestätigung, Ausblenden und „nicht diese Person“ überstehen ein erneutes
    /// Erkennen mit leicht verschobenen Rechtecken; ein neues Gesicht startet leer.
    #[test]
    fn user_decisions_survive_redetection() {
        let (mut cat, imgs) = catalog_with_images(1);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        let a = [0.1, 0.1, 0.2, 0.2];
        let b = [0.5, 0.1, 0.2, 0.2];
        let r = [0.1, 0.6, 0.2, 0.2];
        let ids = cat
            .save_faces(
                imgs[0],
                &[
                    nf(a, face(0, 0.1)),
                    nf(b, face(3, 0.1)),
                    nf(r, face(6, 0.1)),
                ],
                &mut idx,
            )
            .unwrap();
        // a: bestätigt als Anna, b: ausgeblendet, r: „nicht diese Person“
        let anna_group = cat.face(ids[0]).unwrap().person_id.unwrap();
        let anna = cat.name_person(anna_group, "Anna", &mut c).unwrap();
        cat.hide_face(ids[1]).unwrap();
        let other = cat.face(ids[2]).unwrap().person_id.unwrap();
        cat.reject_face(ids[2]).unwrap();

        let mut idx = cat.people_index().unwrap();
        let shift = |m: [f32; 4]| [m[0] + 0.02, m[1] + 0.01, m[2], m[3]];
        let new = cat
            .save_faces(
                imgs[0],
                &[
                    nf(shift(a), face(0, 0.1)),
                    nf(shift(b), face(3, 0.1)),
                    nf(shift(r), face(6, 0.1)),
                    nf([0.7, 0.7, 0.1, 0.1], face(9, 0.1)),
                ],
                &mut idx,
            )
            .unwrap();
        let get = |id| {
            cat.conn
                .query_row(
                    "SELECT person_id, confirmed, rejected_person, hidden FROM faces WHERE id = ?1",
                    [id],
                    |r| {
                        Ok((
                            r.get::<_, Option<i64>>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, Option<i64>>(2)?,
                            r.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(get(new[0]), (Some(anna), 1, None, 0));
        assert_eq!(get(new[1]), (None, 0, None, 1));
        let f2 = get(new[2]);
        assert_eq!((f2.1, f2.2, f2.3), (0, Some(other), 0));
        assert_ne!(
            f2.0,
            Some(other),
            "abgelehnte Gruppe nicht erneut vorgeschlagen"
        );
        assert_eq!(get(new[3]).1, 0);
        assert_eq!(get(new[3]).2, None);
        assert_eq!(get(new[3]).3, 0);
        assert_eq!(
            cat.image_faces(imgs[0]).unwrap().len(),
            3,
            "ausgeblendetes nicht sichtbar"
        );
    }

    #[test]
    fn rect_overlap_matching_is_greedy_and_thresholded() {
        let kept = |rect| KeptFace {
            rect,
            person: None,
            confirmed: false,
            rejected: None,
            hidden: true,
        };
        let k = [kept([0.0, 0.0, 0.2, 0.2])];
        let faces = [
            nf([0.01, 0.0, 0.2, 0.2], vec![1.0]),
            nf([0.0, 0.0, 0.2, 0.2], vec![1.0]),
            nf([0.5, 0.5, 0.2, 0.2], vec![1.0]),
        ];
        // Das genauere Gesicht bekommt das frühere, jedes nur einmal
        assert_eq!(match_kept_faces(&k, &faces), vec![None, Some(0), None]);
    }

    #[test]
    fn one_face_per_person_and_photo() {
        let (mut cat, imgs) = catalog_with_images(1);
        let mut idx = cat.people_index().unwrap();
        // Zwei sehr ähnliche Gesichter auf demselben Foto (z. B. Zwillinge)
        let nf = |e| NewFace {
            rect: [0.1, 0.1, 0.2, 0.2],
            score: 0.9,
            embedding: e,
        };
        cat.save_faces(imgs[0], &[nf(face(0, 0.1)), nf(face(0, 0.12))], &mut idx)
            .unwrap();
        let f = cat.image_faces(imgs[0]).unwrap();
        assert_eq!(f.len(), 2);
        assert_ne!(f[0].person_id, f[1].person_id);
    }

    /// Mehrere Fotos auf einmal einer anderen Person zuordnen bzw. aus einer
    /// Person herausnehmen – alle, nicht nur das erste.
    #[test]
    fn reassigns_faces_of_several_photos() {
        let (mut cat, imgs) = catalog_with_images(4);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        for &i in &imgs {
            add(&mut cat, &mut idx, i, face(0, 0.1));
        }
        let group = cat.image_faces(imgs[0]).unwrap()[0].person_id.unwrap();
        let anna = cat.name_person(group, "Anna", &mut c).unwrap();
        assert_eq!(cat.faces_of_images(&imgs).unwrap().len(), 4);

        // Drei der vier Fotos zeigen in Wahrheit Ben
        let wrong: Vec<i64> = cat
            .faces_of_images(&imgs[1..])
            .unwrap()
            .iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(wrong.len(), 3);
        let ben = cat
            .reassign_faces(&wrong, Some("Ben"), &mut c)
            .unwrap()
            .unwrap();
        let anna_imgs = cat
            .query_images(&ImageQuery::new(Scope::Person { id: anna }))
            .unwrap();
        assert_eq!(anna_imgs.len(), 1, "nur noch das erste Foto bei Anna");
        let ben_faces = cat.person_faces(ben).unwrap();
        assert_eq!(ben_faces.len(), 3);
        assert!(ben_faces.iter().all(|f| f.confirmed));

        // Aus Ben wieder herausnehmen: alle drei, und nicht erneut vorgeschlagen
        cat.reassign_faces(&wrong, None, &mut c).unwrap();
        assert!(cat.person_faces(ben).unwrap().is_empty());
        cat.name_person(anna, "Anna", &mut c).unwrap();
        let back: Vec<_> = cat.faces_of_images(&imgs[1..]).unwrap();
        assert!(back.iter().all(|f| f.person_id != Some(ben)));
        // Leerer Name wird abgelehnt
        assert!(cat.reassign_faces(&wrong, Some("  "), &mut c).is_err());
    }

    #[test]
    fn people_can_be_put_into_groups() {
        let (mut cat, imgs) = catalog_with_images(3);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[0], face(0, 0.1));
        add(&mut cat, &mut idx, imgs[1], face(3, 0.1));
        let g0 = cat.image_faces(imgs[0]).unwrap()[0].person_id.unwrap();
        let g1 = cat.image_faces(imgs[1]).unwrap()[0].person_id.unwrap();
        let anna = cat.name_person(g0, "Anna", &mut c).unwrap();
        let ben = cat.name_person(g1, "Ben", &mut c).unwrap();

        let fam = cat.create_person_group(" Familie ").unwrap();
        assert_eq!(
            cat.create_person_group("familie").unwrap(),
            fam,
            "gleicher Name"
        );
        let friends = cat.create_person_group("Freunde").unwrap();
        assert!(cat.create_person_group("  ").is_err());
        cat.set_person_group(&[anna], Some(fam)).unwrap();
        cat.set_person_group(&[ben], Some(friends)).unwrap();
        let group_of = |cat: &Catalog, id| {
            cat.list_people()
                .unwrap()
                .into_iter()
                .find(|p| p.id == id)
                .unwrap()
                .group_id
        };
        assert_eq!(group_of(&cat, anna), Some(fam));
        assert_eq!(
            cat.person_groups()
                .unwrap()
                .iter()
                .map(|g| g.name.as_str())
                .collect::<Vec<_>>(),
            ["Familie", "Freunde"]
        );

        // Zusammenlegen per Umbenennen
        assert_eq!(cat.rename_person_group(friends, "familie").unwrap(), fam);
        assert_eq!(group_of(&cat, ben), Some(fam));
        assert_eq!(cat.person_groups().unwrap().len(), 1);

        // Personen zusammenführen: Gruppe bleibt
        cat.set_person_group(&[anna], None).unwrap();
        let merged = cat.name_person(ben, "Anna", &mut c).unwrap();
        assert_eq!((merged, group_of(&cat, anna)), (anna, Some(fam)));

        // Gruppe löschen: Personen bleiben, ohne Gruppe
        cat.delete_person_group(fam).unwrap();
        assert_eq!(group_of(&cat, anna), None);
        assert!(cat.person_groups().unwrap().is_empty());
    }

    /// Umbenennen einer schon benannten Person behält offene Vorschläge;
    /// ein vorhandener Name führt zusammen.
    #[test]
    fn renames_named_person() {
        let (mut cat, imgs) = catalog_with_images(3);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[0], face(0, 0.1));
        let group = cat.image_faces(imgs[0]).unwrap()[0].person_id.unwrap();
        let max = cat.name_person(group, "Max", &mut c).unwrap();
        // Neues Foto wird Max nur vorgeschlagen
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[1], face(0, 0.12));
        assert!(!cat.image_faces(imgs[1]).unwrap()[0].confirmed);

        assert_eq!(
            cat.name_person(max, "Max Mustermann", &mut c).unwrap(),
            max,
            "gleiche Person"
        );
        let faces = cat.person_faces(max).unwrap();
        assert!(
            faces
                .iter()
                .all(|f| f.person_name.as_deref() == Some("Max Mustermann"))
        );
        assert_eq!(
            faces.iter().filter(|f| f.confirmed).count(),
            1,
            "Vorschlag bleibt offen"
        );

        // Umbenennen auf einen vorhandenen Namen führt zusammen
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[2], face(3, 0.0));
        let g2 = cat.image_faces(imgs[2]).unwrap()[0].person_id.unwrap();
        let erika = cat.name_person(g2, "Erika", &mut c).unwrap();
        assert_eq!(
            cat.name_person(erika, "max mustermann", &mut c).unwrap(),
            max
        );
        assert_eq!(cat.person_faces(max).unwrap().len(), 3);
    }

    /// Mehrere Vorschläge auf einmal bestätigen; lose Gesichter bleiben lose.
    #[test]
    fn confirms_several_suggestions() {
        let (mut cat, imgs) = catalog_with_images(4);
        let mut c = None;
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[0], face(0, 0.1));
        let group = cat.image_faces(imgs[0]).unwrap()[0].person_id.unwrap();
        let max = cat.name_person(group, "Max", &mut c).unwrap();
        let mut idx = cat.people_index().unwrap();
        add(&mut cat, &mut idx, imgs[1], face(0, 0.12));
        add(&mut cat, &mut idx, imgs[2], face(0, 0.14));
        let loose = add(&mut cat, &mut idx, imgs[3], face(9, 0.0));
        cat.reject_face(loose).unwrap();
        let open: Vec<i64> = cat
            .person_faces(max)
            .unwrap()
            .iter()
            .filter(|f| !f.confirmed)
            .map(|f| f.id)
            .collect();
        assert_eq!(open.len(), 2);
        let mut ids = open.clone();
        ids.push(loose);
        assert_eq!(cat.confirm_faces(&ids).unwrap(), 2);
        assert!(cat.person_faces(max).unwrap().iter().all(|f| f.confirmed));
        let l = cat.image_faces(imgs[3]).unwrap();
        assert!(
            l[0].person_id.is_none() && !l[0].confirmed,
            "loses Gesicht unverändert"
        );
    }

    /// Wie die App: ein Index für Analyse und Klicks, nur bei Bedarf neu aufgebaut.
    fn analyse(cat: &mut Catalog, cache: &mut Option<PeopleIndex>, image: i64, es: &[Vec<f32>]) {
        if cache.as_ref().is_none_or(|i| !cat.people_index_current(i)) {
            *cache = Some(cat.people_index().unwrap());
        }
        let faces: Vec<NewFace> = es
            .iter()
            .map(|e| NewFace {
                rect: [0.1, 0.1, 0.2, 0.2],
                score: 0.9,
                embedding: e.clone(),
            })
            .collect();
        cat.save_faces(image, &faces, cache.as_mut().unwrap())
            .unwrap();
    }

    /// Ablauf mit weitergereichtem Index (`cached`) bzw. – wie früher – mit
    /// einem für jeden Klick neu aufgebauten. Liefert den Endzustand.
    fn scenario(cached: bool) -> Vec<(i64, Option<String>, bool)> {
        let (mut cat, imgs) = catalog_with_images(8);
        let mut cache: Option<PeopleIndex> = None;
        // Nach jedem Klick: Index exakt wie frisch aufgebaut (bzw. früher: verworfen)
        let after_click = |cat: &Catalog, cache: &mut Option<PeopleIndex>| {
            if !cached {
                *cache = None;
                return;
            }
            let c = cache.as_ref().expect("Index bleibt erhalten");
            assert!(cat.people_index_current(c));
            assert!(c.stale.is_empty());
            assert_eq!(c.clusters, cat.people_index().unwrap().clusters);
        };
        macro_rules! click {
            ($call:expr) => {{
                let mut fresh = None;
                let idx = if cached { &mut cache } else { &mut fresh };
                let r = $call(&mut cat, idx);
                after_click(&cat, &mut cache);
                r
            }};
        }
        let first = |cat: &Catalog, img: i64| cat.image_faces(img).unwrap()[0].clone();

        analyse(&mut cat, &mut cache, imgs[0], &[face(0, 0.1)]);
        analyse(&mut cat, &mut cache, imgs[1], &[face(0, 0.2)]);
        analyse(&mut cat, &mut cache, imgs[2], &[face(1, 0.1)]);
        analyse(
            &mut cat,
            &mut cache,
            imgs[3],
            &[face(0, 0.15), face(1, 0.2)],
        );
        let g = first(&cat, imgs[0]).person_id.unwrap();
        let anna = click!(|c: &mut Catalog, i| c.name_person(g, "Anna", i).unwrap());
        analyse(&mut cat, &mut cache, imgs[4], &[face(0, 0.12)]);
        analyse(&mut cat, &mut cache, imgs[5], &[face(2, 0.0)]);
        // Erneut analysiert: Annas Gesicht auf Foto 1 verschwindet
        analyse(&mut cat, &mut cache, imgs[1], &[face(1, 0.05)]);
        let f5 = first(&cat, imgs[5]).id;
        click!(|c: &mut Catalog, i| c.assign_face(f5, "Carl", i).unwrap());
        let ben_faces: Vec<i64> = cat
            .faces_of_images(&[imgs[2], imgs[3]])
            .unwrap()
            .iter()
            .filter(|f| f.person_id != Some(anna))
            .map(|f| f.id)
            .collect();
        let ben = click!(|c: &mut Catalog, i| c
            .reassign_faces(&ben_faces, Some("Ben"), i)
            .unwrap()
            .unwrap());
        let f4 = first(&cat, imgs[4]).id;
        click!(|c: &mut Catalog, i| c.reassign_faces(&[f4], None, i).unwrap());
        analyse(&mut cat, &mut cache, imgs[6], &[face(1, 0.3)]);
        analyse(&mut cat, &mut cache, imgs[7], &[face(0, 0.3), face(4, 0.0)]);
        click!(|c: &mut Catalog, i| c.name_person(ben, "Benjamin", i).unwrap());
        let g7 = cat
            .image_faces(imgs[7])
            .unwrap()
            .into_iter()
            .find(|f| f.person_name.is_none())
            .unwrap()
            .person_id
            .unwrap();
        click!(|c: &mut Catalog, i| c.name_person(g7, "anna", i).unwrap());

        let mut out: Vec<_> = cat
            .faces_of_images(&imgs)
            .unwrap()
            .into_iter()
            .map(|f| (f.id, f.person_name, f.confirmed))
            .collect();
        out.sort_by_key(|f| f.0);
        out
    }

    /// Der weitergereichte Index liefert dieselben Zuordnungen wie ein für
    /// jeden Klick neu aufgebauter und entspricht danach exakt einem Neuaufbau.
    #[test]
    fn cached_index_matches_rebuilt() {
        let cached = scenario(true);
        assert_eq!(cached, scenario(false));
        assert!(cached.iter().any(|f| f.1.as_deref() == Some("Benjamin")));
    }
}
