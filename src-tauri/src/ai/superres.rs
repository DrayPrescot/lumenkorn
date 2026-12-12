//! Super-Auflösung im Hintergrund (Rechnung: `lumenkorn_develop::superres`,
//! Modell: `lumenkorn_ai::upscale`). Je Foto entsteht neben dem Original eine
//! neue DNG-Datei `Name-SR.dng` mit doppelter Kantenlänge, die gleich im
//! Katalog steht – mit der Bearbeitung des Originals (ohne das, was schon
//! eingerechnet ist), seinen KI-Masken, Bewertung, Schlagworten, Metadaten und
//! Ort. Das Original bleibt unverändert. Ist das Foto zugeschnitten, wird nur
//! der Zuschnitt vergrößert (`superres::plan`); was dabei entsteht, zeigt
//! `superres_plan` vorab im Dialog. Fortschritt per `superres-progress`.
//! Nicht über MCP.

use super::*;
use lumenkorn_ai::upscale::Upscaler;
use lumenkorn_core::formats::ImageKind;
use lumenkorn_develop::MaskSource;
use lumenkorn_develop::superres::{self, SrInput, Window};

/// Höchstens so viele Fotos auf einmal
const MAX_PHOTOS: usize = 500;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct SuperresProgress {
    done: usize,
    total: usize,
    current: Option<String>,
    /// Kacheln des laufenden Fotos
    tiles_done: usize,
    tiles_total: usize,
    /// Neue Fotos im Katalog
    created: Vec<i64>,
    failed: Vec<String>,
    finished: bool,
    cancelled: bool,
}

fn not_installed() -> Error {
    Error::Invalid(
        tr_s(
            "Die Super-Auflösung ist noch nicht installiert. Lade sie über „KI“ unten links.",
            "Super resolution is not installed yet. Download it via “AI” at the bottom left.",
        )
        .into(),
    )
}

fn upscaler(state: &AppState) -> Result<Arc<Upscaler>, Error> {
    state.usage.touch(Slot::Interactive);
    if !models::status(&state.data_dir).upscale_ready {
        return Err(not_installed());
    }
    lazy_model(
        state,
        &state.ai.upscaler,
        tr_s(
            "Nomos Compact (Super-Auflösung)",
            "Nomos Compact (super resolution)",
        ),
        || {
            // Modell aus 1.2.14/1.2.15 (nur CPU) einmalig für die GPU umbauen
            models::upgrade_upscale(&state.data_dir).map_err(err)?;
            let path = models::upscale_dir(&state.data_dir).join(models::UPSCALE_MODEL);
            Upscaler::load(&path).map_err(err)
        },
    )
}

/// Was beim Vergrößern eines Fotos entsteht (für den Dialog)
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuperresPlan {
    id: i64,
    /// Größe nach Drehen und Zuschnitt vorher und im Ergebnis; `None` ohne
    /// Bildmaße im Katalog
    before: Option<(usize, usize)>,
    after: Option<(usize, usize)>,
    /// Pixel, die das Modell rechnet (Zuschnitt mit Rand bzw. ganzes Foto)
    input_pixels: Option<usize>,
    /// Nur der Zuschnitt wird vergrößert
    cropped: bool,
    /// Zugeschnitten, aber mit Perspektivkorrektur: das ganze Foto
    perspective: bool,
    too_large: bool,
}

/// Plant die Vergrößerung der Fotos `ids` anhand von Katalog und Bearbeitung
#[tauri::command]
pub async fn superres_plan(app: AppHandle, ids: Vec<i64>) -> Result<Vec<SuperresPlan>, Error> {
    if ids.len() > MAX_PHOTOS {
        return Err(Error::Invalid(tr!(
            "Bitte 1 bis {MAX_PHOTOS} Fotos auswählen.",
            "Please select 1 to {MAX_PHOTOS} photos."
        )));
    }
    crate::blocking(app, move |state| {
        crate::read_catalog(state, |cat| {
            let mut out = Vec::with_capacity(ids.len());
            for &id in &ids {
                let dims = cat
                    .image(id)
                    .ok()
                    .and_then(|d| Some((d.width?, d.height?)))
                    .filter(|&(w, h)| w > 0 && h > 0)
                    .map(|(w, h)| (w as usize, h as usize));
                let params = cat.develop_params(id).unwrap_or_default();
                out.push(match dims {
                    Some((w, h)) => {
                        let p = superres::plan(w, h, &params);
                        SuperresPlan {
                            id,
                            before: Some(p.before),
                            after: Some(p.after),
                            input_pixels: Some(p.input_pixels),
                            cropped: p.window.is_some(),
                            perspective: p.perspective,
                            too_large: w * h > superres::MAX_SOURCE_PIXELS
                                || p.input_pixels > superres::MAX_INPUT_PIXELS,
                        }
                    }
                    None => SuperresPlan {
                        id,
                        before: None,
                        after: None,
                        input_pixels: None,
                        cropped: false,
                        perspective: false,
                        too_large: false,
                    },
                });
            }
            Ok(out)
        })
    })
    .await
}

/// Vergrößert die Fotos `ids` nacheinander im Hintergrund.
#[tauri::command(async)]
pub fn superres_start(app: AppHandle, ids: Vec<i64>) -> Result<(), Error> {
    if ids.is_empty() || ids.len() > MAX_PHOTOS {
        return Err(Error::Invalid(tr!(
            "Bitte 1 bis {MAX_PHOTOS} Fotos auswählen.",
            "Please select 1 to {MAX_PHOTOS} photos."
        )));
    }
    if !models::status(&app.state::<AppState>().data_dir).upscale_ready {
        return Err(not_installed());
    }
    // Solange die Anmeldung besteht, wird das Modell nicht entladen
    let claim = crate::task::claim(&app, |t| &t.superres)?.full_res()?;
    claim.spawn("superres", move |app, claim| {
        let state = app.state::<AppState>();
        let p = Mutex::new(SuperresProgress {
            total: ids.len(),
            ..Default::default()
        });
        let emit = |p: &SuperresProgress| {
            let _ = app.emit("superres-progress", p.clone());
        };
        // Kachelfortschritt höchstens ~10-mal je Sekunde
        let last = Mutex::new(std::time::Instant::now());
        for (i, id) in ids.iter().enumerate() {
            if claim.task().cancelled() {
                p.locked().cancelled = true;
                break;
            }
            let name = state
                .catalog
                .locked()
                .thumb_job(*id)
                .ok()
                .and_then(|j| {
                    Path::new(&j.path)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| id.to_string());
            {
                let mut g = p.locked();
                g.done = i;
                g.current = Some(name.clone());
                g.tiles_done = 0;
                g.tiles_total = 0;
                emit(&g);
            }
            let tiles = |done: usize, total: usize| {
                let mut l = last.locked();
                if done == 0 || done >= total || l.elapsed().as_millis() >= 100 {
                    *l = std::time::Instant::now();
                    let mut g = p.locked();
                    g.tiles_done = done;
                    g.tiles_total = total;
                    emit(&g);
                }
            };
            let t = std::time::Instant::now();
            let res =
                crate::task::catch_panic(|| enhance_one(app, &state, *id, claim.task(), &tiles));
            match res {
                Ok(new_id) => {
                    log::info!("Super-Auflösung von {name} in {:.1?}", t.elapsed());
                    p.locked().created.push(new_id);
                }
                Err(_) if claim.task().cancelled() => {
                    p.locked().cancelled = true;
                    break;
                }
                Err(e) => {
                    log::warn!("Super-Auflösung von {name}: {e}");
                    p.locked().failed.push(format!("{name}: {e}"));
                }
            }
            // Bis ~1,5 GB je Foto (RAW, Quelle, Kacheln) zurückgeben
            lumenkorn_develop::release_large_caches();
        }
        state.worker.submit(Job::Thumbs);
        let _ = app.emit("catalog-updated", ());
        // Vor der Meldung freigeben: Die Oberfläche darf gleich neu starten
        drop(claim);
        let mut g = p.locked();
        g.done = g.total;
        g.current = None;
        g.finished = true;
        emit(&g);
    })
}

/// Bricht vor dem nächsten Foto bzw. der nächsten Kachel ab; halbe Ergebnisse
/// werden verworfen.
#[tauri::command]
pub fn superres_cancel(state: State<AppState>) {
    state.tasks.superres.cancel();
}

/// Ein Foto vergrößern; liefert das neue Foto im Katalog
fn enhance_one(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    task: &crate::task::Task,
    tiles: &dyn Fn(usize, usize),
) -> Result<i64, Error> {
    let (job, params, meta, dims) = {
        let cat = state.catalog.locked();
        let job = cat.thumb_job(id)?;
        let params = cat.develop_params(id)?;
        let dims = cat.image(id).ok().and_then(|d| Some((d.width?, d.height?)));
        // Alle Metadaten des Fotos, auch der Ort (wie beim Übernehmen ins Original)
        let mut meta = cat
            .export_meta(id)
            .inspect_err(|e| log::warn!("Metadaten für {id}: {e}"))
            .unwrap_or_default();
        meta.gps = cat.location(id).ok().flatten().map(|l| (l.lat, l.lon));
        (job, params, meta, dims)
    };
    let photo = Path::new(&job.path);
    // Vorab laut Katalog (spart das Laden eines viel zu großen Fotos): mit
    // Bildmaßen wie geplant, sonst an der langen Kante, als wäre es 3:1
    let too_big = match dims {
        Some((w, h)) if w > 0 && h > 0 => {
            let (w, h) = (w as usize, h as usize);
            w * h > superres::MAX_SOURCE_PIXELS
                || superres::plan(w, h, &params).input_pixels > superres::MAX_INPUT_PIXELS
        }
        _ => job
            .long_edge
            .is_some_and(|e| (e as usize).pow(2) / 3 > superres::MAX_SOURCE_PIXELS),
    };
    if too_big {
        return Err(too_large());
    }
    let src = Source::load(
        photo,
        job.kind == ImageKind::Raw,
        job.orientation.map(|o| o as u16),
        None,
    )?;
    if src.image.width * src.image.height > superres::MAX_SOURCE_PIXELS {
        return Err(too_large());
    }
    let denoised = params.denoise.as_ref().and_then(|d| {
        let p = lumenkorn_develop::denoised::path(&state.denoised_dir, &d.id)?;
        lumenkorn_develop::denoised::read(&p, Some(src.image.long_edge())).ok()
    });
    let mut input = SrInput::prepare(
        src,
        &params,
        &crate::develop::render_opts(state, denoised.as_ref()),
    );
    drop(denoised);
    // Nur den Zuschnitt (mit Rand) vergrößern
    let full = (input.image.width, input.image.height);
    let plan = superres::plan(full.0, full.1, &params);
    if plan.input_pixels > superres::MAX_INPUT_PIXELS {
        return Err(too_large());
    }
    if let Some(w) = plan.window {
        input.crop_to(w);
    }

    let target = free_target(state, photo)?;
    let staging = lumenkorn_core::scanner::bake_staging_path(&target);
    let up = upscaler(state)?;
    let written = {
        let _g = analysis_guard(state, tr_s("Super-Auflösung", "Super resolution"));
        let mut model = |x: Vec<f32>, w: usize, h: usize| {
            up.run(x, w, h)
                .map_err(|e| lumenkorn_develop::Error::Params(e.to_string()))
        };
        superres::write(
            &staging,
            &input,
            Some(&meta),
            &mut model,
            tiles,
            task.cancel_flag(),
        )
    };
    drop(input);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&staging);
        return Err(e.into());
    }
    // Nie eine vorhandene Datei ersetzen (könnte inzwischen entstanden sein)
    if std::fs::symlink_metadata(&target).is_ok() {
        let _ = std::fs::remove_file(&staging);
        return Err(Error::Invalid(tr!(
            "{} gibt es schon",
            "{} already exists",
            target.display()
        )));
    }
    if let Err(e) = std::fs::rename(&staging, &target) {
        let _ = std::fs::remove_file(&staging);
        return Err(e.into());
    }

    // In den Katalog aufnehmen wie ein zusammengefügtes Foto
    let root_id = state.catalog.locked().image_root(id)?;
    let report = lumenkorn_core::scanner::scan_paths(
        &state.catalog,
        root_id,
        std::slice::from_ref(&target),
        &|_| {},
    );
    let target_str = target.to_string_lossy().into_owned();
    let adopt = || state.catalog.locked().adopt_capture_info(&target_str, id);
    let mut new_id = adopt()?;
    if new_id.is_none() {
        // Die Ordnerüberwachung scannte gleichzeitig: kurz warten
        std::thread::sleep(std::time::Duration::from_millis(1500));
        new_id = adopt()?;
    }
    let new_id = new_id.ok_or_else(|| {
        Error::Invalid(tr!(
            "{} ist nicht im Katalog angekommen",
            "{} did not arrive in the catalog",
            target.display()
        ))
    })?;
    let mut result = plan.params;
    copy_ai_masks(state, &mut result, new_id, plan.window.map(|w| (w, full)));
    {
        let mut cat = state.catalog.locked();
        cat.copy_user_data(id, new_id)?;
        cat.save_develop(&[new_id], &result)?;
    }
    match report {
        Ok(r) => {
            let _ = app.emit("library-changed", r);
        }
        Err(e) => log::warn!(
            "Super-Auflösung: Katalog-Scan von {}: {e}",
            target.display()
        ),
    }
    Ok(new_id)
}

fn too_large() -> Error {
    Error::Invalid(tr!(
        "Das Foto ist zu groß: Vergrößert werden Fotos bzw. Zuschnitte bis {} MP (Fotos bis {} MP).",
        "The photo is too large: photos or crops up to {} MP can be enlarged (photos up to {} MP).",
        superres::MAX_INPUT_PIXELS / 1_000_000,
        superres::MAX_SOURCE_PIXELS / 1_000_000
    ))
}

/// `Name-SR.dng` neben dem Foto, sonst `Name-SR-2.dng` …: weder auf der Platte
/// noch im Katalog vergeben
fn free_target(state: &AppState, photo: &Path) -> Result<PathBuf, Error> {
    let dir = photo.parent().unwrap_or(Path::new("."));
    let stem = photo
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Foto".into());
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}-SR.dng")
        } else {
            format!("{stem}-SR-{n}.dng")
        };
        let p = dir.join(name);
        let in_library = state
            .catalog
            .locked()
            .library_paths(&[p.to_string_lossy().into_owned()])
            .map_or(true, |s| !s.is_empty());
        if std::fs::symlink_metadata(&p).is_err() && !in_library {
            return Ok(p);
        }
    }
    Err(Error::Invalid(tr!(
        "Kein freier Name für {}",
        "No free name for {}",
        photo.display()
    )))
}

/// KI-Masken gehören zu einem Foto (Dateiname mit dessen ID, beim Löschen des
/// Fotos aufgeräumt): Für die neue Fassung werden sie kopiert. Masken sind
/// normiert und passen auf die doppelte Größe; wurde nur ein Ausschnitt
/// (`window` in einer Quelle der Größe `full`) vergrößert, wird die Maske
/// dafür neu abgetastet. Fehlt eine Datei, bleibt die Maske wie sie ist (sie
/// lässt sich neu berechnen).
fn copy_ai_masks(
    state: &AppState,
    params: &mut DevelopParams,
    new_id: i64,
    window: Option<(Window, (usize, usize))>,
) {
    for layer in &mut params.masks {
        for shape in &mut layer.shapes {
            let lumenkorn_develop::params::MaskShape::Raster { mask_id, kind, .. } = shape else {
                continue;
            };
            let (Some(from), new) = (state.masks.path(mask_id), MaskFiles::new_id(new_id, kind))
            else {
                continue;
            };
            let Some(to) = state.masks.path(&new) else {
                continue;
            };
            let res = match window {
                Some((w, (fw, fh))) => match state.masks.get(mask_id) {
                    Some(m) => state
                        .masks
                        .put(&new, &superres::window_mask(&m, fw, fh, w))
                        .map_err(|e| e.to_string()),
                    None => Err(tr_s("nicht lesbar", "not readable").into()),
                },
                None => std::fs::copy(&from, &to)
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
            };
            match res {
                Ok(()) => *mask_id = new,
                Err(e) => log::warn!("Maske {mask_id} nicht kopiert: {e}"),
            }
        }
    }
}
