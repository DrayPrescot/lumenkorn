//! Neubelichtung: die Oberfläche (Tiefe und Richtung) je Foto einmal mit
//! MoGe-2 schätzen und wie eine KI-Maske ablegen.

use super::*;
use lumenkorn_ai::surface::{self, Surface};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelightMap {
    /// ID der Karte im Maskenordner
    map: String,
    /// Brennweite, lange Kante = 1
    focal: f32,
}

fn surface_model(state: &AppState) -> Result<Arc<Surface>, Error> {
    state.usage.touch(Slot::Interactive);
    if !models::status(&state.data_dir).relight_ready {
        return Err(Error::Invalid(
            tr_s(
                "Das Licht-Modell ist noch nicht installiert. Lade es über „KI“ unten links.",
                "The light model is not installed yet. Download it via “AI” at the bottom left.",
            )
            .into(),
        ));
    }
    lazy_model(
        state,
        &state.ai.surface,
        tr_s("MoGe-2 (Licht)", "MoGe-2 (light)"),
        || {
            Surface::load(&models::relight_dir(&state.data_dir).join(surface::MODEL_FILE))
                .map_err(err)
        },
    )
}

/// Schätzt die Oberfläche des Fotos und legt sie unter einer **neuen** ID ab
/// (wie Masken: „Rückgängig“ und Schnappschüsse verweisen auf die alte).
#[tauri::command]
pub async fn relight_map(app: AppHandle, id: i64) -> Result<RelightMap, Error> {
    blocking(app, move |state| {
        let model = surface_model(state)?;
        let t = std::time::Instant::now();
        // Erst das Foto laden (RAW-Dekodierung): Bricht das ab, ist es kein KI-Absturz
        let input = unedited(state, id, surface::MAP_EDGE)?;
        let _g = analysis_guard(state, tr_s("Oberfläche (Licht)", "Surface (light)"));
        let est = model.estimate(&input).map_err(err)?;
        log::info!("Oberfläche für Bild {id} in {:.2?}", t.elapsed());
        let map = MaskFiles::new_id(id, "licht");
        state.masks.put_geometry(&map, &est.map)?;
        Ok(RelightMap {
            map,
            focal: est.focal,
        })
    })
    .await
}
