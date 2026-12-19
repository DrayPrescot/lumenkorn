#!/usr/bin/env python3
"""
AI Model Benchmark Pipeline for Lumenkorn.

Compares Lumenkorn's currently installed ONNX models against newer open-source
alternatives (MIT / Apache 2.0) on:
  - Disk size (MB)
  - Session load time (ms)
  - Warm inference latency (mean / median / min ms)
  - Peak RSS memory delta (MB)
  - Task-specific quality metrics & visual side-by-side output PNGs

Usage:
    python benchmark.py --images "D:/VSCode/Lumenkorn/TestImages" --lumenkorn-ki "$APPDATA/io.github.drayprescot.lumenkorn/ki"
"""

from __future__ import annotations

import argparse
import gc
import json
import math
import os
import statistics
import time
import urllib.request
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image

try:
    import onnxruntime as ort
except ImportError as exc:
    raise SystemExit(
        "onnxruntime is required. Install into a venv:\n"
        "  pip install onnxruntime numpy pillow psutil huggingface_hub"
    ) from exc

try:
    import psutil
except ImportError:
    psutil = None


# Candidate open-source ONNX models (all permissive MIT / Apache 2.0)
CANDIDATES: dict[str, list[dict[str, str]]] = {
    "segmentation": [
        {
            "name": "BEN2_Base (MIT)",
            "repo": "PramaLLC/BEN2",
            "filename": "BEN2_Base.onnx",
            "local_name": "ben2_base.onnx",
        },
        {
            "name": "BiRefNet_lite (MIT)",
            "repo": "onnx-community/BiRefNet_lite-ONNX",
            "filename": "onnx/model.onnx",
            "local_name": "birefnet_lite.onnx",
        },
    ],
    "clip": [
        {
            "name": "SigLIP2-base-patch16-224-q8 (Apache-2.0)",
            "repo": "onnx-community/siglip2-base-patch16-224-ONNX",
            "filename": "onnx/vision_model_quantized.onnx",
            "local_name": "siglip2_vision_q8.onnx",
        },
        {
            "name": "SigLIP2-base-patch16-224-fp16 (Apache-2.0)",
            "repo": "onnx-community/siglip2-base-patch16-224-ONNX",
            "filename": "onnx/vision_model_fp16.onnx",
            "local_name": "siglip2_vision_fp16.onnx",
        },
    ],
    "faces": [
        {
            "name": "AuraFace-v1 (Apache-2.0)",
            "repo": "fal/AuraFace-v1",
            "filename": "glintr100.onnx",
            "local_name": "auraface_glintr100.onnx",
        },
    ],
}


def rss_mb() -> float:
    if psutil is None:
        return 0.0
    return psutil.Process(os.getpid()).memory_info().rss / (1024 * 1024)


def file_size_mb(paths: list[Path]) -> float:
    total = sum(p.stat().st_size for p in paths if p.is_file())
    return round(total / (1024 * 1024), 2)


def make_session(model_path: Path, threads: int = 0) -> tuple[ort.InferenceSession, float, float]:
    gc.collect()
    mem_before = rss_mb()
    opts = ort.SessionOptions()
    opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    if threads > 0:
        opts.intra_op_num_threads = threads
    t0 = time.perf_counter()
    sess = ort.InferenceSession(str(model_path), sess_options=opts, providers=["CPUExecutionProvider"])
    load_ms = (time.perf_counter() - t0) * 1000.0
    mem_delta = max(0.0, rss_mb() - mem_before)
    return sess, round(load_ms, 1), round(mem_delta, 1)


def psnr(a: np.ndarray, b: np.ndarray) -> float:
    mse = float(np.mean((a.astype(np.float64) - b.astype(np.float64)) ** 2))
    if mse < 1e-12:
        return 99.0
    return round(10.0 * math.log10((255.0 ** 2) / mse), 2)


def mask_edge_sharpness(mask: np.ndarray) -> float:
    """Mean gradient magnitude along transition pixels (0.05..0.95). Higher = crisper edges."""
    gx = np.abs(np.diff(mask, axis=1, prepend=mask[:, :1]))
    gy = np.abs(np.diff(mask, axis=0, prepend=mask[:1, :]))
    grad = np.hypot(gx, gy)
    band = (mask > 0.05) & (mask < 0.95)
    if not np.any(band):
        return 0.0
    return round(float(np.mean(grad[band])), 4)


def mask_iou(a: np.ndarray, b: np.ndarray, thresh: float = 0.5) -> float:
    ba = a >= thresh
    bb = b >= thresh
    union = np.logical_or(ba, bb).sum()
    if union == 0:
        return 1.0
    return round(float(np.logical_and(ba, bb).sum() / union), 4)


def sigmoid(x: np.ndarray) -> np.ndarray:
    return 1.0 / (1.0 + np.exp(-np.clip(x, -30.0, 30.0)))


def download_candidate(spec: dict[str, str], cache_dir: Path) -> Path | None:
    target = cache_dir / spec["local_name"]
    if target.is_file() and target.stat().st_size > 1000:
        return target
    try:
        from huggingface_hub import hf_hub_download

        downloaded = hf_hub_download(
            repo_id=spec["repo"],
            filename=spec["filename"],
            local_dir=str(cache_dir / spec["repo"].replace("/", "__")),
        )
        return Path(downloaded)
    except Exception as exc:
        print(f"  [SKIP] Could not download {spec['name']}: {exc}")
        return None


def bench_segmentation_model(
    name: str,
    model_path: Path,
    images: list[Path],
    out_dir: Path,
    warmup: int = 1,
) -> dict[str, Any]:
    sess, load_ms, mem_mb = make_session(model_path)
    inp = sess.get_inputs()[0]
    shape = inp.shape
    # Determine input H, W dynamically (default 1024x1024)
    h = shape[2] if len(shape) >= 4 and isinstance(shape[2], int) else 1024
    w = shape[3] if len(shape) >= 4 and isinstance(shape[3], int) else 1024
    is_fp16 = "float16" in inp.type

    def prep(img_path: Path) -> np.ndarray:
        im = Image.open(img_path).convert("RGB").resize((w, h), Image.Resampling.BILINEAR)
        arr = np.asarray(im, dtype=np.float32) / 255.0
        # ImageNet normalization
        mean = np.array([0.485, 0.456, 0.406], dtype=np.float32)
        std = np.array([0.229, 0.224, 0.225], dtype=np.float32)
        arr = (arr - mean) / std
        arr = np.transpose(arr, (2, 0, 1))[None, ...]
        return arr.astype(np.float16 if is_fp16 else np.float32)

    # Warmup
    sample_x = prep(images[0])
    for _ in range(warmup):
        sess.run(None, {inp.name: sample_x})

    times: list[float] = []
    masks: dict[str, np.ndarray] = {}
    sharpnesses: list[float] = []
    coverages: list[float] = []

    for img_path in images:
        x = prep(img_path)
        t0 = time.perf_counter()
        outs = sess.run(None, {inp.name: x})
        dt = (time.perf_counter() - t0) * 1000.0
        times.append(dt)

        pred = np.asarray(outs[0], dtype=np.float32)
        while pred.ndim > 2:
            pred = pred[0]
        if pred.min() < 0.0 or pred.max() > 1.0:
            pred = sigmoid(pred)
        pred = np.clip(pred, 0.0, 1.0)
        masks[img_path.name] = pred
        sharpnesses.append(mask_edge_sharpness(pred))
        coverages.append(float(np.mean(pred >= 0.5)))

        safe_name = name.lower().replace(" ", "_").replace("(", "").replace(")", "").replace("/", "_")
        out_path = out_dir / f"seg_{safe_name}_{img_path.stem}.png"
        Image.fromarray((pred * 255.0).astype(np.uint8)).save(out_path)

    return {
        "task": "segmentation",
        "model": name,
        "size_mb": file_size_mb([model_path]),
        "input": f"{w}x{h} ({inp.type})",
        "load_ms": load_ms,
        "mem_delta_mb": mem_mb,
        "latency_mean_ms": round(statistics.mean(times), 1),
        "latency_median_ms": round(statistics.median(times), 1),
        "latency_min_ms": round(min(times), 1),
        "edge_sharpness_mean": round(statistics.mean(sharpnesses), 4),
        "coverage_mean": round(statistics.mean(coverages), 3),
        "_masks": masks,
    }


def bench_vision_encoder(
    name: str,
    model_path: Path,
    images: list[Path],
    warmup: int = 1,
) -> dict[str, Any]:
    sess, load_ms, mem_mb = make_session(model_path)
    inp = sess.get_inputs()[0]
    shape = inp.shape
    h = shape[2] if len(shape) >= 4 and isinstance(shape[2], int) else 224
    w = shape[3] if len(shape) >= 4 and isinstance(shape[3], int) else 224
    is_fp16 = "float16" in inp.type

    def prep(img_path: Path) -> np.ndarray:
        im = Image.open(img_path).convert("RGB").resize((w, h), Image.Resampling.BICUBIC)
        arr = np.asarray(im, dtype=np.float32) / 255.0
        mean = np.array([0.48145466, 0.4578275, 0.40821073], dtype=np.float32)
        std = np.array([0.26862954, 0.26130258, 0.27577711], dtype=np.float32)
        arr = (arr - mean) / std
        arr = np.transpose(arr, (2, 0, 1))[None, ...]
        return arr.astype(np.float16 if is_fp16 else np.float32)

    sample_x = prep(images[0])
    for _ in range(warmup):
        sess.run(None, {inp.name: sample_x})

    times: list[float] = []
    embs = []
    for img_path in images:
        x = prep(img_path)
        t0 = time.perf_counter()
        outs = sess.run(None, {inp.name: x})
        times.append((time.perf_counter() - t0) * 1000.0)
        vec = np.asarray(outs[0], dtype=np.float32).reshape(-1)
        norm = np.linalg.norm(vec)
        if norm > 0:
            vec = vec / norm
        embs.append(vec)

    # Pairwise cosine diversity (lower mean off-diagonal = better semantic separation)
    mat = np.stack(embs)
    sim = mat @ mat.T
    n = sim.shape[0]
    off_diag = sim[~np.eye(n, dtype=bool)] if n > 1 else np.array([0.0])

    return {
        "task": "vision_encoder",
        "model": name,
        "size_mb": file_size_mb([model_path]),
        "input": f"{w}x{h} ({inp.type})",
        "embedding_dim": int(embs[0].shape[0]),
        "load_ms": load_ms,
        "mem_delta_mb": mem_mb,
        "latency_mean_ms": round(statistics.mean(times), 1),
        "latency_median_ms": round(statistics.median(times), 1),
        "latency_min_ms": round(min(times), 1),
        "mean_offdiag_cos": round(float(np.mean(off_diag)), 4),
    }


def bench_denoise_baseline(model_path: Path, images: list[Path], out_dir: Path) -> dict[str, Any]:
    sess, load_ms, mem_mb = make_session(model_path)
    inp = sess.get_inputs()[0]
    tile = 256
    times: list[float] = []
    psnr_noisy_list: list[float] = []
    psnr_denoised_list: list[float] = []
    rng = np.random.default_rng(42)
    sigma = 25.0 / 255.0

    for img_path in images[:3]:
        im = Image.open(img_path).convert("RGB")
        cw, ch = im.size
        left = max(0, (cw - tile) // 2)
        top = max(0, (ch - tile) // 2)
        crop = np.asarray(im.crop((left, top, left + tile, top + tile)), dtype=np.float32) / 255.0
        noisy = np.clip(crop + rng.normal(0.0, sigma, crop.shape).astype(np.float32), 0.0, 1.0)
        # DRUNet expects separate 'image' [B, 3, H, W] and 'sigma' [B, 1, H, W] inputs (or 4ch legacy)
        input_names = [i.name for i in sess.get_inputs()]
        t0 = time.perf_counter()
        if "sigma" in input_names and len(input_names) >= 2:
            img_chw = np.transpose(noisy, (2, 0, 1))[None, ...]
            sig_chw = np.full((1, 1, tile, tile), sigma, dtype=np.float32)
            outs = sess.run(None, {"image": img_chw, "sigma": sig_chw})
        else:
            noise_map = np.full((tile, tile, 1), sigma, dtype=np.float32)
            x = np.transpose(np.concatenate([noisy, noise_map], axis=2), (2, 0, 1))[None, ...]
            outs = sess.run(None, {inp.name: x})
        times.append((time.perf_counter() - t0) * 1000.0)

        den = np.clip(np.transpose(np.asarray(outs[0][0], dtype=np.float32), (1, 2, 0)), 0.0, 1.0)
        psnr_noisy_list.append(psnr(crop * 255.0, noisy * 255.0))
        psnr_denoised_list.append(psnr(crop * 255.0, den * 255.0))

        # Save side-by-side (clean | noisy | denoised)
        panel = np.concatenate([crop, noisy, den], axis=1)
        Image.fromarray((panel * 255.0).astype(np.uint8)).save(out_dir / f"denoise_drunet_{img_path.stem}.png")

    return {
        "task": "denoise",
        "model": "DRUNet (current)",
        "size_mb": file_size_mb([model_path]),
        "input": f"{tile}x{tile} (sigma=25/255)",
        "load_ms": load_ms,
        "mem_delta_mb": mem_mb,
        "latency_mean_ms": round(statistics.mean(times), 1),
        "psnr_noisy_db": round(statistics.mean(psnr_noisy_list), 2),
        "psnr_output_db": round(statistics.mean(psnr_denoised_list), 2),
        "psnr_gain_db": round(statistics.mean(psnr_denoised_list) - statistics.mean(psnr_noisy_list), 2),
    }


def bench_upscale_baseline(model_path: Path, images: list[Path], out_dir: Path) -> dict[str, Any]:
    sess, load_ms, mem_mb = make_session(model_path)
    inp = sess.get_inputs()[0]
    tile = 256
    times: list[float] = []
    psnr_bicubic: list[float] = []
    psnr_sr: list[float] = []

    for img_path in images[:3]:
        im = Image.open(img_path).convert("RGB")
        cw, ch = im.size
        left = max(0, (cw - tile) // 2)
        top = max(0, (ch - tile) // 2)
        hr = im.crop((left, top, left + tile, top + tile))
        lr = hr.resize((tile // 2, tile // 2), Image.Resampling.BICUBIC)
        bic = lr.resize((tile, tile), Image.Resampling.BICUBIC)

        x = np.transpose(np.asarray(lr, dtype=np.float32) / 255.0, (2, 0, 1))[None, ...]
        t0 = time.perf_counter()
        outs = sess.run(None, {inp.name: x})
        times.append((time.perf_counter() - t0) * 1000.0)

        sr = np.clip(np.transpose(np.asarray(outs[0][0], dtype=np.float32), (1, 2, 0)), 0.0, 1.0)
        hr_arr = np.asarray(hr, dtype=np.float32)
        psnr_bicubic.append(psnr(hr_arr, np.asarray(bic, dtype=np.float32)))
        psnr_sr.append(psnr(hr_arr, sr * 255.0))

        panel = np.concatenate([np.asarray(bic, dtype=np.float32) / 255.0, sr, hr_arr / 255.0], axis=1)
        Image.fromarray((panel * 255.0).astype(np.uint8)).save(out_dir / f"upscale_nomos_{img_path.stem}.png")

    return {
        "task": "upscale",
        "model": "2xNomosUni_compact (current)",
        "size_mb": file_size_mb([model_path]),
        "input": f"{tile // 2}x{tile // 2} -> {tile}x{tile}",
        "load_ms": load_ms,
        "mem_delta_mb": mem_mb,
        "latency_mean_ms": round(statistics.mean(times), 1),
        "psnr_bicubic_db": round(statistics.mean(psnr_bicubic), 2),
        "psnr_output_db": round(statistics.mean(psnr_sr), 2),
        "psnr_gain_vs_bicubic_db": round(statistics.mean(psnr_sr) - statistics.mean(psnr_bicubic), 2),
    }


def bench_face_embedder(name: str, model_path: Path, warmup: int = 2) -> dict[str, Any]:
    sess, load_ms, mem_mb = make_session(model_path)
    inp = sess.get_inputs()[0]
    shape = inp.shape
    h = shape[2] if len(shape) >= 4 and isinstance(shape[2], int) else 112
    w = shape[3] if len(shape) >= 4 and isinstance(shape[3], int) else 112
    x = np.random.default_rng(7).normal(0.0, 1.0, (1, 3, h, w)).astype(np.float32)
    for _ in range(warmup):
        sess.run(None, {inp.name: x})
    times = []
    out_dim = 0
    for _ in range(10):
        t0 = time.perf_counter()
        outs = sess.run(None, {inp.name: x})
        times.append((time.perf_counter() - t0) * 1000.0)
        out_dim = int(np.asarray(outs[0]).size)
    return {
        "task": "faces",
        "model": name,
        "size_mb": file_size_mb([model_path]),
        "input": f"{w}x{h} ({inp.type})",
        "embedding_dim": out_dim,
        "load_ms": load_ms,
        "mem_delta_mb": mem_mb,
        "latency_mean_ms": round(statistics.mean(times), 1),
        "latency_median_ms": round(statistics.median(times), 1),
        "latency_min_ms": round(min(times), 1),
    }


def write_markdown(results: list[dict[str, Any]], path: Path) -> None:
    lines = [
        "# Lumenkorn KI-Modell-Benchmark",
        "",
        f"- **ONNX Runtime:** `{ort.__version__}` (`CPUExecutionProvider`)",
        f"- **Zeitpunkt:** {time.strftime('%Y-%m-%d %H:%M:%S')}",
        "",
    ]
    tasks = sorted({r["task"] for r in results})
    for task in tasks:
        rows = [r for r in results if r["task"] == task]
        lines.append(f"## Aufgabe: `{task}`")
        lines.append("")
        lines.append("| Modell | Größe (MB) | Input | Load (ms) | RAM-Δ (MB) | Latenz Ø (ms) | Qualitäts-/Ergebnis-Metriken |")
        lines.append("| :--- | ---: | :--- | ---: | ---: | ---: | :--- |")
        for r in rows:
            extra = []
            for k in (
                "edge_sharpness_mean",
                "coverage_mean",
                "iou_vs_baseline",
                "embedding_dim",
                "mean_offdiag_cos",
                "psnr_output_db",
                "psnr_gain_db",
                "psnr_gain_vs_bicubic_db",
            ):
                if k in r:
                    extra.append(f"`{k}`={r[k]}")
            lines.append(
                f"| {r['model']} | {r['size_mb']:.2f} | `{r.get('input', '-')}` | "
                f"{r['load_ms']:.1f} | {r['mem_delta_mb']:.1f} | {r['latency_mean_ms']:.1f} | "
                f"{', '.join(extra) if extra else '-'} |"
            )
        lines.append("")
    path.write_text("\n".join(lines), encoding="utf-8")


def main() -> None:
    ap = argparse.ArgumentParser(description="Lumenkorn AI model benchmark pipeline")
    ap.add_argument("--images", required=True, help="Directory with test JPG/PNG images")
    ap.add_argument(
        "--lumenkorn-ki",
        default=str(Path(os.environ.get("APPDATA", "")) / "io.github.drayprescot.lumenkorn" / "ki"),
        help="Path to Lumenkorn's installed ki/ folder",
    )
    ap.add_argument("--out", default=str(Path(__file__).parent / "outputs"), help="Output folder")
    ap.add_argument("--cache", default=str(Path(__file__).parent / "models_cache"), help="Candidate model cache")
    ap.add_argument("--max-images", type=int, default=5, help="Max test images per task")
    ap.add_argument("--download-candidates", action="store_true", help="Download candidate open-source ONNX models from Hugging Face")
    args = ap.parse_args()

    img_dir = Path(args.images)
    ki_dir = Path(args.lumenkorn_ki)
    out_dir = Path(args.out)
    cache_dir = Path(args.cache)
    out_dir.mkdir(parents=True, exist_ok=True)
    cache_dir.mkdir(parents=True, exist_ok=True)

    images = sorted(
        p for p in img_dir.iterdir() if p.is_file() and p.suffix.lower() in {".jpg", ".jpeg", ".png"}
    )[: args.max_images]
    if not images:
        raise SystemExit(f"No JPG/PNG images found in {img_dir}")

    print(f"Found {len(images)} test images; ONNX Runtime {ort.__version__}")
    results: list[dict[str, Any]] = []

    # 1. Segmentation (IS-Net vs candidates)
    subject = ki_dir / "masken" / "subject.onnx"
    baseline_masks: dict[str, np.ndarray] = {}
    if subject.is_file():
        print(f"Benchmarking baseline segmentation: {subject.name} ...")
        r = bench_segmentation_model("IS-Net (current)", subject, images, out_dir)
        baseline_masks = r.pop("_masks", {})
        results.append(r)
    if args.download_candidates:
        for spec in CANDIDATES["segmentation"]:
            p = download_candidate(spec, cache_dir)
            if p is not None:
                print(f"Benchmarking candidate segmentation: {spec['name']} ...")
                try:
                    r = bench_segmentation_model(spec["name"], p, images, out_dir)
                    cm = r.pop("_masks", {})
                    if baseline_masks and cm:
                        ious = []
                        for k, bm in baseline_masks.items():
                            if k in cm:
                                c_img = cm[k]
                                if c_img.shape != bm.shape:
                                    c_img = np.asarray(
                                        Image.fromarray((c_img * 255).astype(np.uint8)).resize(
                                            (bm.shape[1], bm.shape[0]), Image.Resampling.BILINEAR
                                        ),
                                        dtype=np.float32,
                                    ) / 255.0
                                ious.append(mask_iou(bm, c_img))
                        r["iou_vs_baseline"] = round(statistics.mean(ious), 4)
                    results.append(r)
                except Exception as exc:
                    print(f"  [ERROR] {spec['name']}: {exc}")

    # 2. Vision encoder (CLIP ViT-B/32 vs SigLIP 2)
    clip_vis = ki_dir / "clip-vit-b32" / "vision.onnx"
    if clip_vis.is_file():
        print(f"Benchmarking baseline vision encoder: {clip_vis.name} ...")
        results.append(bench_vision_encoder("CLIP ViT-B/32 q8 (current)", clip_vis, images))
    if args.download_candidates:
        for spec in CANDIDATES["clip"]:
            p = download_candidate(spec, cache_dir)
            if p is not None:
                print(f"Benchmarking candidate vision encoder: {spec['name']} ...")
                try:
                    results.append(bench_vision_encoder(spec["name"], p, images))
                except Exception as exc:
                    print(f"  [ERROR] {spec['name']}: {exc}")

    # 3. Denoise baseline (DRUNet)
    drunet = ki_dir / "entrauschen" / "drunet.onnx"
    if drunet.is_file():
        print(f"Benchmarking baseline denoiser: {drunet.name} ...")
        results.append(bench_denoise_baseline(drunet, images, out_dir))

    # 4. Upscale baseline (2xNomosUni Compact)
    upscale = ki_dir / "vergroessern" / "upscale-v2.onnx"
    if not upscale.is_file():
        upscale = ki_dir / "vergroessern" / "upscale.onnx"
    if upscale.is_file():
        print(f"Benchmarking baseline upscaler: {upscale.name} ...")
        results.append(bench_upscale_baseline(upscale, images, out_dir))

    # 5. Face embedder (SFace vs AuraFace-v1)
    sface = ki_dir / "gesichter" / "sface.onnx"
    if sface.is_file():
        print(f"Benchmarking baseline face embedder: {sface.name} ...")
        results.append(bench_face_embedder("SFace (current)", sface))
    if args.download_candidates:
        for spec in CANDIDATES["faces"]:
            p = download_candidate(spec, cache_dir)
            if p is not None:
                print(f"Benchmarking candidate face embedder: {spec['name']} ...")
                try:
                    results.append(bench_face_embedder(spec["name"], p))
                except Exception as exc:
                    print(f"  [ERROR] {spec['name']}: {exc}")

    json_path = out_dir / "benchmark_results.json"
    md_path = out_dir / "benchmark_report.md"
    json_path.write_text(json.dumps(results, indent=2), encoding="utf-8")
    write_markdown(results, md_path)
    print(f"\nDone! Results written to:\n  {json_path}\n  {md_path}")


if __name__ == "__main__":
    main()
