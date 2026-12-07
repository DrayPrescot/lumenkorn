//! Reparatur in der App: Auswahl in voller Auflösung auswerten, mit LaMa
//! füllen oder (Hautretusche) ausbessern, Flicken speichern.

use crate::AppState;
use crate::ai::{analysis_guard, err, lazy_model};
use lumenkorn_ai::inpaint::{self, Inpainter};
use lumenkorn_ai::models;
use lumenkorn_core::Error;
use lumenkorn_core::LockExt;
use lumenkorn_core::formats::ImageKind;
use lumenkorn_core::maskstore::MaskFiles;
use lumenkorn_develop::i18n::tr_s;
use lumenkorn_develop::retouch::{self, SpotKind, Thoroughness};
use lumenkorn_develop::{
    DenoiseRef, DevelopParams, ImageF32, MaskLayer, MaskShape, RepairMethod, Source, Stroke,
};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct RepairState {
    model: Mutex<Option<Arc<Inpainter>>>,
}

/// Entlädt LaMa, wenn gerade keine Reparatur läuft.
pub(crate) fn release_model(state: &AppState) -> bool {
    !state.tasks.repair.is_running() && crate::ai::drop_if_unused(&state.repair.model)
}

fn inpainter(state: &AppState) -> Result<Arc<Inpainter>, Error> {
    state.usage.touch(crate::memory::Slot::Interactive);
    if !models::status(&state.data_dir).repair_ready {
        return Err(Error::Invalid(
            tr_s(
                "Die KI-Reparatur ist noch nicht installiert. Lade sie über „KI“ unten links.",
                "AI repair is not installed yet. Download it via “AI” at the bottom left.",
            )
            .into(),
        ));
    }
    lazy_model(
        state,
        &state.repair.model,
        tr_s("LaMa (Reparatur)", "LaMa (repair)"),
        || {
            Inpainter::load(&models::repair_dir(&state.data_dir).join(inpaint::MODEL_FILE))
                .map_err(err)
        },
    )
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct RepairProgress {
    image_id: i64,
    done: usize,
    total: usize,
}

/// Berechnet eine Reparatur in voller Auflösung und liefert die ID des Flickens.
/// `denoise`: aktuelle Rauschreduzierung – der Flicken wird auf dem
/// entrauschten Bild berechnet, damit er zur Umgebung passt.
#[tauri::command]
pub async fn repair_compute(
    app: AppHandle,
    image_id: i64,
    shapes: Vec<MaskShape>,
    denoise: Option<DenoiseRef>,
    lens: Option<bool>,
    method: Option<RepairMethod>,
) -> Result<String, Error> {
    // Fortschritt wird über `app` gemeldet
    let events = app.clone();
    crate::blocking(app, move |state| {
        // Wird auch nach Fehlern und Panics in `compute` wieder frei
        let _claim = crate::task::claim(&events, |t| &t.repair)?.full_res()?;
        compute(
            &events,
            state,
            image_id,
            shapes,
            denoise,
            lens.unwrap_or(false),
            method.unwrap_or_default(),
        )
    })
    .await
}

/// Das Foto in voller Auflösung, wie es angezeigt wird: mit eingemischter
/// Rauschreduzierung und, bei `lens`, objektivkorrigiert (die Pipeline setzt
/// solche Flicken nach der Korrektur ein). `lens` des Ergebnisses ist danach
/// leer, damit beim Entwickeln nicht doppelt korrigiert wird.
fn load_full(
    state: &AppState,
    image_id: i64,
    denoise: Option<DenoiseRef>,
    lens: bool,
) -> Result<Source, Error> {
    let job = state.catalog.locked().thumb_job(image_id)?;
    let mut src = Source::load(
        Path::new(&job.path),
        job.kind == ImageKind::Raw,
        job.orientation.map(|o| o as u16),
        None,
    )?;
    // Rauschreduzierung einmischen wie in der Pipeline
    if let Some(d) = denoise.filter(|d| d.amount > 0.0)
        && let Some(p) = lumenkorn_develop::denoised::path(&state.denoised_dir, &d.id)
        && let Ok(dn) = lumenkorn_develop::denoised::read(&p, None)
        && dn.width == src.image.width
        && dn.height == src.image.height
    {
        let a = (d.amount / 100.0).clamp(0.0, 1.0);
        for (o, n) in src.image.data.iter_mut().zip(&dn.data) {
            for k in 0..3 {
                o[k] += (n[k] - o[k]) * a;
            }
        }
    }
    if let Some(l) = src.lens.take()
        && lens
    {
        src.image = l.apply(&src.image);
    }
    Ok(src)
}

/// Fortschritt der Reparatur an die Oberfläche melden
fn progress_events(app: &AppHandle, image_id: i64) -> impl Fn(usize, usize) + '_ {
    move |done, total| {
        let _ = app.emit(
            "repair-progress",
            RepairProgress {
                image_id,
                done,
                total,
            },
        );
    }
}

/// Auswahl in voller Auflösung
fn selection(state: &AppState, shapes: Vec<MaskShape>, img: &ImageF32) -> Vec<f32> {
    let layer = MaskLayer {
        shapes,
        ..Default::default()
    };
    lumenkorn_develop::masks::evaluate(
        &layer,
        img.width,
        img.height,
        state.masks.as_ref(),
        Some(img),
    )
}

/// Flicken unter neuer ID ablegen; Vorschaubild und Vorschau neu erzeugen lassen
fn store(
    state: &AppState,
    image_id: i64,
    patch: lumenkorn_develop::repair::Patch,
) -> Result<String, Error> {
    let id = MaskFiles::new_id(image_id, "rep");
    state.repairs.put(&id, patch)?;
    state.cache.remove(image_id);
    Ok(id)
}

fn compute(
    app: &AppHandle,
    state: &AppState,
    image_id: i64,
    shapes: Vec<MaskShape>,
    denoise: Option<DenoiseRef>,
    lens: bool,
    method: RepairMethod,
) -> Result<String, Error> {
    // Ohne LaMa gar nicht erst laden
    let model = match method {
        RepairMethod::Inpaint => Some(inpainter(state)?),
        RepairMethod::Heal => None,
    };
    let t = std::time::Instant::now();
    let src = load_full(state, image_id, denoise, lens)?;
    let (w, h) = (src.image.width, src.image.height);
    let alpha = selection(state, shapes, &src.image);
    let progress = progress_events(app, image_id);
    let cancel = state.tasks.repair.cancel_flag();
    let patch = match &model {
        Some(model) => {
            let _g = analysis_guard(state, tr_s("Reparatur", "Repair"));
            model
                .repair(&src.image, &alpha, &progress, cancel)
                .map_err(err)?
        }
        None => retouch::heal(&src.image, &alpha, &progress, cancel)?,
    };
    let parts = patch.parts.len();
    let id = store(state, image_id, patch)?;
    log::info!(
        "Reparatur ({method:?}) für Bild {image_id}: {parts} Bereiche in {:.2?} ({w}×{h})",
        t.elapsed()
    );
    Ok(id)
}

/// Ergebnis der automatischen Hautretusche
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetouchResult {
    /// Gefundene Gesichter (groß genug für die Suche)
    faces: usize,
    /// Gefundene Unreinheiten und Muttermale (auch nicht ausgebesserte)
    blemishes: usize,
    moles: usize,
    /// Die ausgebesserten Stellen als Pinselpunkte (eine Form)
    shapes: Vec<MaskShape>,
    /// ID des Flickens; `None`, wenn nichts auszubessern war
    result: Option<String>,
}

/// Höchstens so viele Stellen je Foto (Grenze der Pinselstriche einer Form)
const MAX_SPOTS: usize = 1024;

/// „Hautunreinheiten entfernen“: Gesichter suchen, Unreinheiten (bei `moles`
/// auch Muttermale) finden und ausbessern, so gründlich wie `level`. Die
/// Stellen kommen als Auswahl zurück, damit sie sich wie jede Reparatur
/// bearbeiten lassen.
#[tauri::command]
pub async fn retouch_auto(
    app: AppHandle,
    image_id: i64,
    denoise: Option<DenoiseRef>,
    lens: Option<bool>,
    moles: bool,
    level: Option<Thoroughness>,
) -> Result<RetouchResult, Error> {
    let events = app.clone();
    crate::blocking(app, move |state| {
        let _claim = crate::task::claim(&events, |t| &t.repair)?.full_res()?;
        auto(
            &events,
            state,
            image_id,
            denoise,
            lens.unwrap_or(false),
            moles,
            level.unwrap_or_default(),
        )
    })
    .await
}

fn auto(
    app: &AppHandle,
    state: &AppState,
    image_id: i64,
    denoise: Option<DenoiseRef>,
    lens: bool,
    moles: bool,
    level: Thoroughness,
) -> Result<RetouchResult, Error> {
    crate::ai::parts_needed(state)?;
    let t = std::time::Instant::now();
    let src = load_full(state, image_id, denoise, lens)?;
    let (w, h) = (src.image.width, src.image.height);
    // Gesichter auf einer kleinen, neutral entwickelten Kopie desselben Bildes
    let input = image::DynamicImage::ImageRgb8(lumenkorn_develop::output::to_rgb8(
        &lumenkorn_develop::render(
            &src.downscaled(lumenkorn_ai::parts::PARTS_EDGE as usize),
            &DevelopParams {
                lens_correction: false,
                ..Default::default()
            },
        ),
    ));
    let faces = crate::ai::face_skin(state, &input, (w, h))?;
    let cancel = state.tasks.repair.cancel_flag();
    let tuning = retouch::Tuning::for_level(level);
    let mut spots = Vec::new();
    for f in &faces {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Invalid(tr_s("Abgebrochen", "Canceled").into()));
        }
        spots.extend(retouch::detect(&src.image, &f.region, &tuning));
    }
    let count = |k: SpotKind| spots.iter().filter(|s| s.kind == k).count();
    let mole_count = count(SpotKind::Mole);
    let blemishes = spots.len() - mole_count;
    let searched = faces
        .iter()
        .filter(|f| f.region.face_size >= retouch::MIN_FACE)
        .count();
    spots.retain(|s| moles || s.kind != SpotKind::Mole);
    spots.sort_by(|a, b| b.score.total_cmp(&a.score));
    spots.truncate(MAX_SPOTS);
    let mut out = RetouchResult {
        faces: searched,
        blemishes,
        moles: mole_count,
        shapes: vec![],
        result: None,
    };
    if spots.is_empty() {
        return Ok(out);
    }
    // Scharfe Punkte: genau der gemessene Radius wird ausgebessert
    let long = w.max(h) as f32;
    out.shapes = vec![MaskShape::Brush {
        strokes: spots
            .iter()
            .map(|s| Stroke {
                points: vec![[s.x / w as f32, s.y / h as f32]],
                radius: s.radius / long,
                feather: 0.0,
                opacity: 1.0,
                erase: false,
            })
            .collect(),
        subtract: false,
    }];
    let alpha = selection(state, out.shapes.clone(), &src.image);
    let patch = retouch::heal(&src.image, &alpha, &progress_events(app, image_id), cancel)?;
    out.result = Some(store(state, image_id, patch)?);
    log::info!(
        "Retusche ({level:?}) für Bild {image_id}: {} Gesichter, {} Stellen in {:.2?}",
        faces.len(),
        spots.len(),
        t.elapsed()
    );
    Ok(out)
}

#[tauri::command]
pub fn repair_cancel(state: State<AppState>) {
    state.tasks.repair.cancel();
}
