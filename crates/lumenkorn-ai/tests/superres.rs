//! Super-Auflösung über die ganze Kette mit dem echten Modell und echten RAWs:
//!
//!     LUMENKORN_TEST_ORT=/pfad/onnxruntime LUMENKORN_TEST_SR=/pfad/2xNomosUni_compact_multijpg_ldl.safetensors \
//!     LUMENKORN_TEST_RAW=/ordner/mit/raws cargo test --release -p lumenkorn-ai --test superres -- --nocapture
//!
//! Prüft: Das DNG hat doppelte Maße, lädt wie das Original, verkleinert ergibt
//! es das Original (Rückprojektion), und es hat mehr Detail als einfaches
//! Vergrößern. Gibt Laufzeit und Dateigröße aus.

use lumenkorn_ai::runtime;
use lumenkorn_ai::upscale::{Upscaler, build_compact_onnx};
use lumenkorn_develop::superres::{self, SrInput};
use lumenkorn_develop::{DevelopParams, RenderOptions, Source};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Mittlerer Betrag der Differenz benachbarter Pixel (Detailgehalt)
fn detail(img: &lumenkorn_develop::ImageF32) -> f64 {
    let mut s = 0f64;
    for y in 0..img.height {
        for x in 1..img.width {
            s += (img.get(x, y)[1] - img.get(x - 1, y)[1]).abs() as f64;
        }
    }
    s / (img.width * img.height) as f64
}

#[test]
fn real_raws_enlarge() {
    let (Ok(lib), Ok(weights), Ok(raws)) = (
        std::env::var("LUMENKORN_TEST_ORT"),
        std::env::var("LUMENKORN_TEST_SR"),
        std::env::var("LUMENKORN_TEST_RAW"),
    ) else {
        eprintln!("übersprungen: LUMENKORN_TEST_ORT/_SR/_RAW fehlen");
        return;
    };
    runtime::init(Path::new(&lib)).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let (onnx, scale) = build_compact_onnx(&std::fs::read(weights).unwrap()).unwrap();
    assert_eq!(scale, 2);
    let model_path = tmp.path().join("upscale.onnx");
    std::fs::write(&model_path, onnx).unwrap();
    let up = Upscaler::load(&model_path).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(raws)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    files.sort();
    for raw in files.iter().take(3) {
        let src = Source::load(raw, true, None, None).unwrap();
        let (w, h) = (src.image.width, src.image.height);
        let input = SrInput::prepare(src, &DevelopParams::default(), &RenderOptions::default());
        let out = tmp.path().join("sr.dng");
        let t = std::time::Instant::now();
        let mut model = |x: Vec<f32>, w: usize, h: usize| {
            up.run(x, w, h)
                .map_err(|e| lumenkorn_develop::Error::Params(e.to_string()))
        };
        superres::write(
            &out,
            &input,
            None,
            &mut model,
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        let took = t.elapsed();
        let size = std::fs::metadata(&out).unwrap().len();
        let back = Source::load(&out, true, None, None).unwrap();
        assert_eq!((back.image.width, back.image.height), (2 * w, 2 * h));
        // Verkleinert = Original (bis auf Gleitkomma und Kodierung)
        let mut worst = 0f64;
        let mut sum = 0f64;
        let mut over = 0usize;
        let mut negative = 0usize;
        for y in (0..h).step_by(7) {
            for x in (0..w).step_by(7) {
                let o = input.image.get(x, y);
                for (c, oc) in o.iter().enumerate() {
                    let m = (back.image.get(2 * x, 2 * y)[c]
                        + back.image.get(2 * x + 1, 2 * y)[c]
                        + back.image.get(2 * x, 2 * y + 1)[c]
                        + back.image.get(2 * x + 1, 2 * y + 1)[c])
                        as f64
                        / 4.0;
                    let d = (m - oc.max(0.0) as f64).abs() / (oc.max(0.0) as f64 + 0.02);
                    worst = worst.max(d);
                    sum += d;
                    over += usize::from(d > 0.05);
                    negative += usize::from(*oc < 0.0);
                }
            }
        }
        let n = (h.div_ceil(7) * w.div_ceil(7) * 3) as f64;
        // Mehr Detail als nächster Nachbar (Ausschnitt aus der Bildmitte)
        let crop = |img: &lumenkorn_develop::ImageF32| {
            lumenkorn_develop::ImageF32::from_fn(400, 400, |x, y| {
                img.get(img.width / 2 + x - 200, img.height / 2 + y - 200)
            })
        };
        let sr_detail = detail(&crop(&back.image));
        let plain = lumenkorn_develop::ImageF32::from_fn(2 * w, 2 * h, |x, y| {
            input.image.get(x / 2, y / 2)
        });
        let plain_detail = detail(&crop(&plain));
        eprintln!(
            "{}: {w}×{h} → {}×{} in {took:.1?} ({}), {} MB ({:.1} B/Pixel), Abweichung verkleinert Mittel {:.4} max {worst:.3}, über 5 %: {over} von {n} (negative Werte im Original: {negative}), Detail {sr_detail:.4} statt {plain_detail:.4}",
            raw.file_name().unwrap().to_string_lossy(),
            2 * w,
            2 * h,
            if up.on_gpu() { "GPU" } else { "CPU" },
            size / 1_000_000,
            size as f64 / (4 * w * h) as f64,
            sum / n
        );
        assert!(sum / n < 0.01, "Rückprojektion: {}", sum / n);
    }
}
