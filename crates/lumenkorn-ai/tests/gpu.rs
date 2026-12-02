//! GPU gegen CPU mit derselben Laufzeitbibliothek (WebGPU-Variante):
//!
//!     LUMENKORN_TEST_ORT_GPU=/pfad/runtime-webgpu/libonnxruntime.so \
//!     LUMENKORN_TEST_DENOISE=/pfad cargo test -p lumenkorn-ai --test gpu
//!
//! Weitere Modelle: `LUMENKORN_TEST_SEG`, `LUMENKORN_TEST_BIOCLIP`, `LUMENKORN_TEST_OWL` (Ordner),
//! `LUMENKORN_TEST_UPSCALE` (Datei `upscale*.onnx` aus dem KI-Ordner, auch eine alte).
//!
//! Unter Windows eine Kopie des Laufzeitordners nehmen: Scheitert ein Modell auf
//! der GPU, merkt sich `nur-cpu.json` neben der Laufzeit das für die App.
//!
//! Ohne Grafikkarte genügt ein Software-Vulkan (Mesa lavapipe) – dann sehr
//! langsam, aber die Ergebnisse sind dieselben.

use lumenkorn_ai::accel::{self, Backend};
use lumenkorn_ai::denoise::{Denoiser, Rgb, build_drunet_onnx};
use lumenkorn_ai::runtime;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

/// Die GPU-Einstellung ist prozessweit – Tests nacheinander ausführen.
static SERIAL: Mutex<()> = Mutex::new(());

fn gpu_lib() -> Option<String> {
    let lib = std::env::var("LUMENKORN_TEST_ORT_GPU").ok()?;
    runtime::init_with(std::path::Path::new(&lib), Backend::Webgpu).unwrap();
    Some(lib)
}

/// IS-Net („Motiv“) auf GPU und CPU: dieselbe Maske.
#[test]
fn subject_on_gpu_matches_cpu() {
    let (Some(_), Ok(dir)) = (gpu_lib(), std::env::var("LUMENKORN_TEST_SEG")) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT_GPU/LUMENKORN_TEST_SEG fehlen");
        return;
    };
    let _g = SERIAL.lock().unwrap();
    let path = PathBuf::from(dir).join("subject.onnx");
    let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(640, 480, |x, y| {
        let d = ((x as f32 - 400.0).powi(2) + (y as f32 - 240.0).powi(2)).sqrt();
        if d < 110.0 {
            image::Rgb([200, 30, 20])
        } else {
            let n = ((x * 31 + y * 17) % 11) as u8;
            image::Rgb([150 + n, 150 + n, 155 + n])
        }
    }));
    let run = |gpu: bool| {
        accel::set_use_gpu(gpu);
        let m = lumenkorn_ai::segment::SubjectModel::load(&path).unwrap();
        assert_eq!(accel::on_gpu("subject.onnx"), gpu);
        let t = std::time::Instant::now();
        let mask = m.predict(&img).unwrap();
        eprintln!(
            "Motiv {}: {:.2?}",
            if gpu { "GPU" } else { "CPU" },
            t.elapsed()
        );
        mask
    };
    let cpu = run(false);
    let gpu = run(true);
    let max = cpu
        .pixels()
        .zip(gpu.pixels())
        .map(|(a, b)| (a[0] as i32 - b[0] as i32).abs())
        .max()
        .unwrap();
    eprintln!("größte Abweichung der Maske: {max}/255");
    assert!(max <= 2, "Masken weichen ab: {max}");
}

/// Segment Anything 2.1 auf GPU und CPU: dieselbe Maske (der Encoder läuft
/// gemischt, im Test etwa 0,1 s statt über 1 s auf der CPU).
#[test]
fn sam_on_gpu_matches_cpu() {
    let (Some(_), Ok(dir)) = (gpu_lib(), std::env::var("LUMENKORN_TEST_SEG")) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT_GPU/LUMENKORN_TEST_SEG fehlen");
        return;
    };
    let _g = SERIAL.lock().unwrap();
    let dir = PathBuf::from(dir);
    let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(640, 480, |x, y| {
        let d = ((x as f32 - 400.0).powi(2) + (y as f32 - 240.0).powi(2)).sqrt();
        if d < 110.0 {
            image::Rgb([200, 30, 20])
        } else {
            let n = ((x * 31 + y * 17) % 11) as u8;
            image::Rgb([150 + n, 150 + n, 155 + n])
        }
    }));
    let click = lumenkorn_ai::segment::Point {
        x: 400.0 / 640.0,
        y: 0.5,
        positive: true,
    };
    let run = |gpu: bool| {
        accel::set_use_gpu(gpu);
        let sam = lumenkorn_ai::segment::Sam::load(
            &dir.join(lumenkorn_ai::models::SAM_ENCODER),
            &dir.join(lumenkorn_ai::models::SAM_DECODER),
        )
        .unwrap();
        let emb = sam.embed(&img).unwrap();
        let t = std::time::Instant::now();
        let emb2 = sam.embed(&img).unwrap();
        eprintln!(
            "SAM 2.1 {}: {:.2?}",
            if gpu { "GPU" } else { "CPU" },
            t.elapsed()
        );
        drop(emb2);
        sam.predict(&emb, &[click]).unwrap()
    };
    let cpu = run(false);
    let gpu = run(true);
    // Als Fläche (über 50 %) vergleichen: Am weichen Saum runden GPU und CPU
    // etwas verschieden
    let (mut both, mut any) = (0u32, 0u32);
    for (a, b) in cpu.pixels().zip(gpu.pixels()) {
        let (a, b) = (a[0] > 127, b[0] > 127);
        both += u32::from(a && b);
        any += u32::from(a || b);
    }
    let iou = both as f32 / any.max(1) as f32;
    eprintln!("SAM: Übereinstimmung GPU/CPU (IoU) {iou:.4}");
    assert!(iou > 0.98, "Masken weichen ab: IoU {iou}");
}

#[test]
fn denoise_on_gpu_matches_cpu() {
    let (Some(_), Ok(dir)) = (gpu_lib(), std::env::var("LUMENKORN_TEST_DENOISE")) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT_GPU/LUMENKORN_TEST_DENOISE fehlen");
        return;
    };
    let _g = SERIAL.lock().unwrap();
    let dir = PathBuf::from(dir);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("drunet.onnx");
    std::fs::write(
        &path,
        build_drunet_onnx(&std::fs::read(dir.join("drunet_color.pth")).unwrap()).unwrap(),
    )
    .unwrap();

    // Klein halten: Software-Vulkan braucht sonst Minuten.
    let clean = image::open(dir.join("clean.png")).unwrap().to_rgb8();
    let (w, h) = (240usize, 176usize);
    let mut seed = 11u64;
    let mut noise = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.12
    };
    let data: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let p = clean
                .get_pixel((i % w) as u32 + 200, (i / w) as u32 + 150)
                .0;
            p.map(|v| ((v as f32 / 255.0).powf(2.2) + noise() * 0.3).max(0.0))
        })
        .collect();
    let img = Rgb {
        width: w,
        height: h,
        data: &data,
    };

    let run = |gpu: bool| {
        accel::set_use_gpu(gpu);
        let d = Denoiser::load(&path).unwrap();
        assert_eq!(d.on_gpu(), gpu, "Modell läuft nicht wie gewünscht");
        let t = std::time::Instant::now();
        let out = d
            .denoise(&img, 1.0, &|_, _| {}, &AtomicBool::new(false))
            .unwrap();
        eprintln!(
            "{} {w}×{h}: {:.2?}",
            if gpu { "GPU" } else { "CPU" },
            t.elapsed()
        );
        out
    };
    let cpu = run(false);
    let gpu = run(true);
    assert!(accel::active().gpu_error.is_none());
    let max = cpu
        .iter()
        .zip(&gpu)
        .flat_map(|(a, b)| (0..3).map(move |c| (a[c] - b[c]).abs()))
        .fold(0f32, f32::max);
    eprintln!("größte Abweichung GPU/CPU: {max:e}");
    assert!(max < 1e-3, "GPU weicht ab: {max}");
    // Wirklich entrauscht und nicht bloß kopiert
    let changed = data
        .iter()
        .zip(&gpu)
        .filter(|(a, b)| (a[0] - b[0]).abs() > 1e-3)
        .count();
    assert!(changed > w * h / 2);
}

/// OWLv2 muss auf der GPU dieselben Rechtecke und Werte liefern wie auf der CPU
/// (die fp16-Datei tut das nicht). `LUMENKORN_TEST_OWL`: Ordner mit Modell und Tokenizer.
#[test]
fn owl_on_gpu_matches_cpu() {
    let (Some(_), Ok(dir)) = (gpu_lib(), std::env::var("LUMENKORN_TEST_OWL")) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT_GPU/LUMENKORN_TEST_OWL fehlen");
        return;
    };
    let _g = SERIAL.lock().unwrap();
    let dir = PathBuf::from(dir);
    // Dunkel: Die fp16-Datei versagte gerade bei dunklen Bildern
    let img = image::RgbImage::from_fn(640, 480, |x, y| {
        let d = ((x as f32 - 400.0).powi(2) + (y as f32 - 240.0).powi(2)).sqrt();
        let n = ((x * 31 + y * 17) % 11) as u8;
        if d < 110.0 {
            image::Rgb([60 + n, 40 + n, 20 + n])
        } else {
            image::Rgb([10 + n, 12 + n, 15 + n])
        }
    });
    let queries = vec![
        "a photo of a person".to_string(),
        "a photo of a bird".to_string(),
    ];
    let run = |gpu: bool| {
        accel::set_use_gpu(gpu);
        let owl = lumenkorn_ai::parts::Owl::load(&dir).unwrap();
        assert_eq!(accel::on_gpu(lumenkorn_ai::parts::OWL_FILE), gpu);
        let t = std::time::Instant::now();
        let d = owl.detect(&img, &queries, 0.0).unwrap();
        eprintln!(
            "OWLv2 ({}): {:.2?}, {} Treffer",
            if gpu { "GPU" } else { "CPU" },
            t.elapsed(),
            d.len()
        );
        d
    };
    let cpu = run(false);
    let gpu = run(true);
    assert!(accel::active().gpu_error.is_none());
    assert_eq!(cpu.len(), gpu.len());
    let mut max = 0f32;
    for (a, b) in cpu.iter().zip(&gpu) {
        for (x, y) in a
            .rect
            .iter()
            .zip(&b.rect)
            .chain(a.scores.iter().zip(&b.scores))
        {
            max = max.max((x - y).abs());
        }
    }
    eprintln!("größte Abweichung GPU/CPU: {max:e}");
    assert!(max < 0.01, "GPU weicht ab: {max}");
}

/// BioCLIP 2: ONNX Runtime legt die Form-Berechnungen (variable Bildzahl) auf
/// die CPU, das Modell selbst muss trotzdem auf der GPU laufen und dasselbe
/// liefern. `LUMENKORN_TEST_BIOCLIP`: Ordner mit `bioclip2-vision-fp16.onnx`.
#[test]
fn bioclip_on_gpu_matches_cpu() {
    let (Some(_), Ok(dir)) = (gpu_lib(), std::env::var("LUMENKORN_TEST_BIOCLIP")) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT_GPU/LUMENKORN_TEST_BIOCLIP fehlen");
        return;
    };
    let _g = SERIAL.lock().unwrap();
    let path = PathBuf::from(dir).join(lumenkorn_ai::animals::BIOCLIP_FILE);
    let images: Vec<image::DynamicImage> = (0..4u32)
        .map(|k| {
            image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(320, 240, |x, y| {
                let d = ((x as f32 - 120.0 - k as f32 * 20.0).powi(2) + (y as f32 - 120.0).powi(2))
                    .sqrt();
                if d < 60.0 {
                    image::Rgb([180, 110 + k as u8 * 30, 40])
                } else {
                    image::Rgb([60, (x % 200) as u8, (y % 180) as u8])
                }
            }))
        })
        .collect();
    let run = |gpu: bool| {
        accel::set_use_gpu(gpu);
        let m = lumenkorn_ai::animals::Bioclip::load(&path).unwrap();
        assert_eq!(m.on_gpu(), gpu, "Modell läuft nicht wie gewünscht");
        let t = std::time::Instant::now();
        let e = m.embed(&images).unwrap();
        eprintln!(
            "BioCLIP {}: {:.2?}",
            if gpu { "GPU" } else { "CPU" },
            t.elapsed()
        );
        e
    };
    let cpu = run(false);
    let gpu = run(true);
    // Embeddings sind L2-normiert: Skalarprodukt = Kosinus
    let min = cpu
        .iter()
        .zip(&gpu)
        .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>())
        .fold(1.0f32, f32::min);
    eprintln!("kleinster Kosinus GPU/CPU: {min:.5}");
    assert!(min > 0.995, "Embeddings weichen ab: {min}");
}

/// Super-Auflösung: Das umgebaute Modell (ohne `PRelu`) rechnet auf der GPU
/// und liefert dasselbe wie auf der CPU.
#[test]
fn upscale_on_gpu_matches_cpu() {
    let (Some(_), Ok(file)) = (gpu_lib(), std::env::var("LUMENKORN_TEST_UPSCALE")) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT_GPU/LUMENKORN_TEST_UPSCALE fehlen");
        return;
    };
    let _g = SERIAL.lock().unwrap();
    let (onnx, scale) = lumenkorn_ai::upscale::rebuild_onnx(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(scale, 2);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("upscale-test.onnx");
    std::fs::write(&path, onnx).unwrap();
    // Kacheln wie in `superres` (256 + 2·24 px), dazwischen eine kleinere vom
    // Bildrand: Eine Sitzung bekommt nacheinander verschiedene Formen
    let tiles = [(304usize, 304usize), (304, 131), (75, 304), (304, 304)];
    let image = |w: usize, h: usize| -> Vec<f32> {
        (0..3 * w * h)
            .map(|i| {
                let (c, p) = (i / (w * h), i % (w * h));
                let (px, py) = (p % w, p / w);
                let edge = if (px / 19 + py / 23) % 2 == 0 {
                    0.25
                } else {
                    0.0
                };
                0.2 + 0.1 * c as f32 + 0.3 * px as f32 / w as f32 + edge
            })
            .collect()
    };
    let run = |gpu: bool| {
        accel::set_use_gpu(gpu);
        let up = lumenkorn_ai::upscale::Upscaler::load(&path).unwrap();
        assert_eq!(up.on_gpu(), gpu, "Modell läuft nicht wie gewünscht");
        // Erster Lauf übersetzt die Shader
        up.run(image(304, 304), 304, 304).unwrap();
        let t = std::time::Instant::now();
        let out: Vec<Vec<f32>> = tiles
            .iter()
            .map(|&(w, h)| up.run(image(w, h), w, h).unwrap())
            .collect();
        eprintln!(
            "Super-Auflösung {}, {} Kacheln: {:.2?}",
            if gpu { "GPU" } else { "CPU" },
            tiles.len(),
            t.elapsed()
        );
        out
    };
    let cpu = run(false);
    let gpu = run(true);
    assert!(accel::active().gpu_error.is_none());
    for ((a, b), (w, h)) in cpu.iter().zip(&gpu).zip(tiles) {
        assert_eq!(a.len(), 3 * w * h * 4);
        assert_eq!(b.len(), a.len());
        let max = a
            .iter()
            .zip(b)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        eprintln!("{w}×{h}: größte Abweichung GPU/CPU {max:e}");
        assert!(max < 1e-3, "GPU weicht ab ({w}×{h}): {max}");
    }
}
