//! Hautretusche an echten Fotos ausprobieren:
//!
//!     LUMENKORN_TEST_ORT=/pfad/onnxruntime.dll cargo run --release -p lumenkorn-ai \
//!         --example retouch -- <masken-ordner> <ausgabe-ordner> <foto[:ausrichtung]> …
//!
//! Der Masken-Ordner enthält OWLv2, Selfie Multiclass und Face Mesh (wie
//! `ki/masken` der App). Je Gesicht entsteht `<foto>-<n>.jpg`: vorher, die
//! gefundenen Stellen (grün = Unreinheit, blau = Muttermal, gelb = Haut-
//! grenze) und nachher. Schwellen lassen sich über `RT="noise_k=3,min_red=0.01"`
//! verändern, Muttermale mit `RT_MOLES=1` mit entfernen.

use image::{Rgb, RgbImage};
use lumenkorn_ai::parts::{self, DetectCache, FaceMesh, Owl, PartModels, PartsSeg};
use lumenkorn_ai::runtime;
use lumenkorn_develop::retouch::{self, SpotKind, Tuning};
use lumenkorn_develop::{DevelopParams, Source, render};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn tuning() -> Tuning {
    // RT_LEVEL: 0 zurückhaltend, 1 normal, 2 gründlich
    let level = match std::env::var("RT_LEVEL").as_deref() {
        Ok("0") => retouch::Thoroughness::Gentle,
        Ok("2") => retouch::Thoroughness::Thorough,
        _ => retouch::Thoroughness::Normal,
    };
    let mut t = Tuning::for_level(level);
    let Ok(s) = std::env::var("RT") else {
        return t;
    };
    for kv in s.split(',').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').expect("RT: name=wert");
        let f: f32 = v.parse().expect("RT: Zahl");
        match k {
            "r_min" => t.r_min = f,
            "r_max" => t.r_max = f,
            "noise_k" => t.noise_k = f,
            "min_dark" => t.min_dark = f,
            "min_red" => t.min_red = f,
            "red_weight" => t.red_weight = f,
            "elongation" => t.elongation = f,
            "dense_count" => t.dense_count = f as usize,
            "dense_radius" => t.dense_radius = f,
            "dense_ratio" => t.dense_ratio = f,
            "mole_red_max" => t.mole_red_max = f,
            "mole_dark" => t.mole_dark = f,
            "mole_red" => t.mole_red = f,
            "shade_red" => t.shade_red = f,
            "mole_sharp" => t.mole_sharp = f,
            "mole_size" => t.mole_size = f,
            "heal_scale" => t.heal_scale = f,
            "min_score" => t.min_score = f,
            "bump_min" => t.bump_min = f,
            "bump_dark" => t.bump_dark = f,
            "bump_lo" => t.bump_dist.0 = f,
            "bump_hi" => t.bump_dist.1 = f,
            "bump_ratio" => t.bump_ratio = f,
            "bump_elongation" => t.bump_elongation = f,
            "work_size" => t.work_size = f,
            _ => panic!("RT: unbekannt {k}"),
        }
    }
    t
}

fn circle(img: &mut RgbImage, cx: f32, cy: f32, r: f32, c: Rgb<u8>) {
    let n = (r * 8.0).max(24.0) as usize;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        for dr in [0.0f32, 1.0] {
            let x = (cx + (r + dr) * a.cos()).round();
            let y = (cy + (r + dr) * a.sin()).round();
            if x >= 0.0 && y >= 0.0 && (x as u32) < img.width() && (y as u32) < img.height() {
                img.put_pixel(x as u32, y as u32, c);
            }
        }
    }
}

/// Künstliche Pickel (rot, weicher Hof) in die Haut setzen, `n` je Gesicht;
/// liefert Mitte und Radius in Pixeln des Fotos.
fn plant(
    img: &mut lumenkorn_develop::ImageF32,
    faces: &[parts::FaceSkin],
    name: &str,
    n: usize,
) -> Vec<(f32, f32, f32)> {
    let mut seed = name.bytes().fold(1_469_598_103_934_665_603u64, |h, b| {
        (h ^ b as u64).wrapping_mul(1_099_511_628_211)
    });
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f32 / (1u64 << 53) as f32
    };
    let mut out: Vec<(f32, f32, f32)> = Vec::new();
    for f in faces {
        let r = &f.region;
        let (mut placed, mut tries) = (0, 0);
        while placed < n && tries < 4000 {
            tries += 1;
            let rp = r.face_size * (0.003 + 0.007 * rnd());
            let amp = 0.5 + 0.5 * rnd();
            let x = r.x as f32 + rnd() * r.width as f32;
            let y = r.y as f32 + rnd() * r.height as f32;
            if out
                .iter()
                .any(|p| (p.0 - x).hypot(p.1 - y) < 4.0 * (p.2 + rp))
            {
                continue;
            }
            // Ganz in der Haut (dreifacher Radius)
            let rr = 3.0 * rp;
            let mut ok = true;
            let ri = rr.ceil() as isize;
            'check: for dy in -ri..=ri {
                for dx in -ri..=ri {
                    let (lx, ly) = (
                        x as isize + dx - r.x as isize,
                        y as isize + dy - r.y as isize,
                    );
                    if lx < 0 || ly < 0 || lx >= r.width as isize || ly >= r.height as isize {
                        ok = false;
                        break 'check;
                    }
                    if ((dx * dx + dy * dy) as f32) <= rr * rr
                        && r.skin[ly as usize * r.width + lx as usize] < 0.9
                    {
                        ok = false;
                        break 'check;
                    }
                }
            }
            if !ok {
                continue;
            }
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    let (px, py) = (x as isize + dx, y as isize + dy);
                    let d2 = (dx * dx + dy * dy) as f32;
                    let p = amp * (-d2 / (2.0 * rp * rp)).exp();
                    let c = &mut img.data[py as usize * img.width + px as usize];
                    c[0] *= 1.0 - 0.06 * p;
                    c[1] *= 1.0 - 0.32 * p;
                    c[2] *= 1.0 - 0.26 * p;
                }
            }
            out.push((x, y, rp));
            placed += 1;
        }
    }
    out
}

fn main() {
    let lib = std::env::var("LUMENKORN_TEST_ORT").expect("LUMENKORN_TEST_ORT fehlt");
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("Masken-Ordner fehlt"));
    let out = PathBuf::from(args.next().expect("Ausgabe-Ordner fehlt"));
    std::fs::create_dir_all(&out).unwrap();
    runtime::init(Path::new(&lib)).unwrap();
    let owl = Owl::load(&dir).unwrap();
    let seg = PartsSeg::load(&dir.join(parts::SEG_FILE)).unwrap();
    let mesh = FaceMesh::load(&dir.join(parts::MESH_FILE)).unwrap();
    let models = PartModels {
        owl: &owl,
        seg: &seg,
        mesh: &mesh,
        sam: None,
    };
    let t = tuning();
    let moles = std::env::var("RT_MOLES").is_ok();
    let mut report = std::fs::File::create(out.join("spots.tsv")).unwrap();
    let synth: usize = std::env::var("RT_SYNTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut synth_log = std::fs::File::create(out.join("synth.tsv")).unwrap();
    for arg in args {
        let (path, o) = match arg.rsplit_once(':') {
            Some((p, o)) if o.len() == 1 => (PathBuf::from(p), o.parse::<u16>().ok()),
            _ => (PathBuf::from(&arg), None),
        };
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let raw = path.extension().is_some_and(|e| {
            !["jpg", "jpeg", "png", "tif", "tiff"]
                .contains(&e.to_string_lossy().to_ascii_lowercase().as_str())
        });
        let time = std::time::Instant::now();
        let mut src = Source::load(&path, raw, o, None).unwrap();
        // Wie die App: objektivkorrigiert, Eingabe der Modelle aus demselben Bild
        if let Some(l) = src.lens.take() {
            src.image = l.apply(&src.image);
        }
        let (w, h) = (src.image.width, src.image.height);
        let input = image::DynamicImage::ImageRgb8(lumenkorn_develop::output::to_rgb8(&render(
            &src.downscaled(2048),
            &DevelopParams {
                lens_correction: false,
                ..Default::default()
            },
        )));
        let mut cache = DetectCache::default();
        let tf = std::time::Instant::now();
        let faces = parts::face_skin(&input, (w, h), &models, &mut cache).unwrap();
        println!(
            "{name}: {w}×{h}, {} Gesichter in {:.2?}",
            faces.len(),
            tf.elapsed()
        );
        if faces.is_empty() {
            continue;
        }
        let mut planted = plant(&mut src.image, &faces, &name, synth);
        // Von Hand nachgemalte Stellen (RT_TRUTH: Name, Art, x, y, r je Zeile)
        if let Ok(file) = std::env::var("RT_TRUTH") {
            for l in std::fs::read_to_string(file).unwrap().lines() {
                let c: Vec<&str> = l.split('\t').collect();
                if c.len() == 5 && c[0] == name && c[1] == "hand" {
                    let v = |i: usize| c[i].parse::<f32>().unwrap();
                    planted.push((v(2), v(3), v(4)));
                }
            }
        }
        let before = lumenkorn_develop::output::to_rgb8(&render(&src, &DevelopParams::default()));
        let mut all = Vec::new();
        let mut marks = Vec::new();
        let mut rejected: Vec<retouch::Rejected> = Vec::new();
        for (n, f) in faces.iter().enumerate() {
            let td = std::time::Instant::now();
            let spots =
                retouch::detect_traced(&src.image, &f.region, &t, &mut |r| rejected.push(r));
            println!(
                "  Gesicht {n}: Größe {:.0} px, {} Stellen ({} Muttermale) in {:.2?}",
                f.region.face_size,
                spots.len(),
                spots.iter().filter(|s| s.kind == SpotKind::Mole).count(),
                td.elapsed()
            );
            for s in &spots {
                writeln!(
                    report,
                    "{name}\t{n}\t{:.0}\t{:.0}\t{:.1}\t{:?}\t{:.2}\t{:.4}\t{:.4}\t{:.4}\t{:.2}",
                    s.x, s.y, s.radius, s.kind, s.score, s.dark, s.red, s.yellow, s.sharpness
                )
                .unwrap();
            }
            marks.push(spots.clone());
            all.extend(
                spots
                    .into_iter()
                    .filter(|s| moles || s.kind != SpotKind::Mole),
            );
            // Punkte für die Suche nach Indizes (Nasenlöcher …)
            let json: Vec<String> = f
                .landmarks
                .iter()
                .map(|p| format!("[{:.1},{:.1}]", p[0], p[1]))
                .collect();
            std::fs::write(
                out.join(format!("{name}-{n}.json")),
                format!(
                    "{{\"region\":[{},{},{},{}],\"pts\":[{}]}}",
                    f.region.x,
                    f.region.y,
                    f.region.width,
                    f.region.height,
                    json.join(",")
                ),
            )
            .unwrap();
        }
        if !planted.is_empty() {
            let blem: Vec<_> = all.iter().filter(|s| s.kind != SpotKind::Mole).collect();
            let hit = |p: &(f32, f32, f32)| {
                blem.iter()
                    .any(|s| (s.x - p.0).hypot(s.y - p.1) < p.2.max(4.0))
            };
            let found = planted.iter().filter(|p| hit(p)).count();
            let extra = blem
                .iter()
                .filter(|s| {
                    !planted
                        .iter()
                        .any(|p| (s.x - p.0).hypot(s.y - p.1) < p.2.max(4.0))
                })
                .count();
            println!(
                "  künstlich: {found}/{} gefunden, {extra} weitere Unreinheiten",
                planted.len()
            );
            // Warum die übrigen fehlen: der deutlichste verworfene Kandidat dort
            let moles: Vec<_> = marks
                .iter()
                .flatten()
                .filter(|s| s.kind == SpotKind::Mole)
                .collect();
            for p in planted.iter().filter(|p| !hit(p)) {
                let near = |x: f32, y: f32| (x - p.0).hypot(y - p.1) < p.2.max(4.0);
                let why = if let Some(m) = moles.iter().find(|m| near(m.x, m.y)) {
                    format!(
                        "Muttermal ({:.2}, d{:.3} r{:.3} k{:.2})",
                        m.score, m.dark, m.red, m.sharpness
                    )
                } else {
                    rejected
                        .iter()
                        .filter(|r| near(r.x, r.y) && !r.reason.starts_with("Licht"))
                        .max_by(|a, b| a.score.total_cmp(&b.score))
                        .map_or("keiner".to_string(), |r| {
                            format!("{} ({:.2})", r.reason, r.score)
                        })
                };
                writeln!(synth_log, "#	{name}	{:.0}	{:.0}	{:.1}	{why}", p.0, p.1, p.2).unwrap();
                // Alles Verworfene in der Nähe (zum Abstimmen)
                if std::env::var("RT_NEAR").is_ok() {
                    for r in rejected.iter().filter(|r| near(r.x, r.y)) {
                        writeln!(
                            synth_log,
                            "##	{:.0}	{:.0}	{} ({:.2})",
                            r.x - p.0,
                            r.y - p.1,
                            r.reason,
                            r.score
                        )
                        .unwrap();
                    }
                }
            }
            writeln!(synth_log, "{name}	{found}	{}	{extra}", planted.len()).unwrap();
        }
        let mut alpha = vec![0f32; w * h];
        for s in &all {
            let r = s.radius;
            let (x0, x1) = (
                (s.x - r).floor().max(0.0) as usize,
                ((s.x + r).ceil() as usize).min(w),
            );
            let (y0, y1) = (
                (s.y - r).floor().max(0.0) as usize,
                ((s.y + r).ceil() as usize).min(h),
            );
            for y in y0..y1 {
                for x in x0..x1 {
                    if (x as f32 + 0.5 - s.x).powi(2) + (y as f32 + 0.5 - s.y).powi(2) <= r * r {
                        alpha[y * w + x] = 1.0;
                    }
                }
            }
        }
        let after = if all.is_empty() {
            before.clone()
        } else {
            let th = std::time::Instant::now();
            let patch =
                retouch::heal(&src.image, &alpha, &|_, _| {}, &AtomicBool::new(false)).unwrap();
            println!(
                "  {} Bereiche ausgebessert in {:.2?}",
                patch.parts.len(),
                th.elapsed()
            );
            let mut healed = src.clone();
            patch.apply(&mut healed.image);
            lumenkorn_develop::output::to_rgb8(&render(&healed, &DevelopParams::default()))
        };
        for (n, f) in faces.iter().enumerate() {
            let r = &f.region;
            let crop = |img: &RgbImage| {
                image::imageops::crop_imm(
                    img,
                    r.x as u32,
                    r.y as u32,
                    r.width as u32,
                    r.height as u32,
                )
                .to_image()
            };
            let a = crop(&before);
            let b = crop(&after);
            let mut m = a.clone();
            // Hautgrenze gelb
            for y in 1..r.height - 1 {
                for x in 1..r.width - 1 {
                    let v = |x: usize, y: usize| r.skin[y * r.width + x] >= 0.5;
                    let c = v(x, y);
                    if c != v(x + 1, y) || c != v(x, y + 1) {
                        m.put_pixel(x as u32, y as u32, Rgb([255, 220, 0]));
                    }
                }
            }
            for s in &marks[n] {
                let c = match s.kind {
                    SpotKind::Blemish => Rgb([0, 255, 60]),
                    SpotKind::Mole => Rgb([40, 120, 255]),
                    SpotKind::Bump => Rgb([255, 40, 220]),
                };
                circle(&mut m, s.x - r.x as f32, s.y - r.y as f32, s.radius, c);
            }
            let (cw, ch) = (a.width(), a.height());
            let mut sheet = RgbImage::new(cw * 3, ch);
            image::imageops::replace(&mut sheet, &a, 0, 0);
            image::imageops::replace(&mut sheet, &m, cw as i64, 0);
            image::imageops::replace(&mut sheet, &b, 2 * cw as i64, 0);
            sheet.save(out.join(format!("{name}-{n}.jpg"))).unwrap();
            a.save(out.join(format!("{name}-{n}-vorher.png"))).unwrap();
            b.save(out.join(format!("{name}-{n}-nachher.png"))).unwrap();
        }
        println!("  gesamt {:.2?}", time.elapsed());
    }
}
