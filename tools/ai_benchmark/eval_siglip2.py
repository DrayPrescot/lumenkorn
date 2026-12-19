#!/usr/bin/env python3
"""
Direct zero-shot tagging comparison: CLIP ViT-B/32 (current) vs SigLIP 2 B/16-224 q8.
Runs BOTH English and German tag vocabularies on real Lumenkorn test photos.
"""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

import numpy as np
import onnxruntime as ort
from huggingface_hub import hf_hub_download
from PIL import Image
from tokenizers import Tokenizer

# Representative German & English photography tags (similar to Lumenkorn vocab)
TAGS_EN = [
    "landscape", "mountain", "forest", "tree", "river", "lake", "ocean", "beach",
    "sky", "cloud", "sunset", "sunrise", "night", "snow", "fog", "rain",
    "city", "street", "building", "architecture", "bridge", "car", "train",
    "person", "portrait", "group of people", "child", "woman", "man",
    "dog", "cat", "bird", "animal", "horse", "flower", "plant", "leaf", "macro",
    "food", "coffee", "indoor", "outdoor", "church", "castle", "boat",
    "autumn", "winter", "spring", "summer", "waterfall", "meadow", "field",
]

TAGS_DE = [
    "Landschaft", "Berg", "Wald", "Baum", "Fluss", "See", "Meer", "Strand",
    "Himmel", "Wolke", "Sonnenuntergang", "Sonnenaufgang", "Nacht", "Schnee", "Nebel", "Regen",
    "Stadt", "Straße", "Gebäude", "Architektur", "Brücke", "Auto", "Zug",
    "Person", "Porträt", "Gruppe von Menschen", "Kind", "Frau", "Mann",
    "Hund", "Katze", "Vogel", "Tier", "Pferd", "Blume", "Pflanze", "Blatt", "Makro",
    "Essen", "Kaffee", "Innenraum", "draußen", "Kirche", "Schloss", "Boot",
    "Herbst", "Winter", "Frühling", "Sommer", "Wasserfall", "Wiese", "Feld",
]


def l2_norm(x: np.ndarray) -> np.ndarray:
    n = np.linalg.norm(x, axis=-1, keepdims=True)
    return x / np.maximum(n, 1e-12)


def run_clip(ki_dir: Path, images: list[Path], tags: list[str], top_k: int = 5):
    clip_dir = ki_dir / "clip-vit-b32"
    vis = ort.InferenceSession(str(clip_dir / "vision.onnx"), providers=["CPUExecutionProvider"])
    txt = ort.InferenceSession(str(clip_dir / "text.onnx"), providers=["CPUExecutionProvider"])
    # Load CLIP tokenizer from HF Xenova mirror (exact match for installed CLIP ONNX)
    clip_tok_p = hf_hub_download(repo_id="Xenova/clip-vit-base-patch32", filename="tokenizer.json")
    tok = Tokenizer.from_file(clip_tok_p)

    sot = 49406
    eot = 49407
    input_ids = np.full((len(tags), 77), eot, dtype=np.int64)
    attn_mask = np.zeros((len(tags), 77), dtype=np.int64)
    for i, t in enumerate(tags):
        ids = [sot] + tok.encode(f"a photo of {t}".lower()).ids[:75] + [eot]
        input_ids[i, : len(ids)] = ids
        attn_mask[i, : len(ids)] = 1

    t_names = [i.name for i in txt.get_inputs()]
    feed = {"input_ids": input_ids}
    if "attention_mask" in t_names:
        feed["attention_mask"] = attn_mask
    txt_out = txt.run(None, feed)[0]
    if txt_out.ndim == 3:
        txt_out = txt_out[:, 0, :]
    t_emb = l2_norm(np.asarray(txt_out, dtype=np.float32))

    results = {}
    mean = np.array([0.48145466, 0.4578275, 0.40821073], dtype=np.float32)
    std = np.array([0.26862954, 0.26130258, 0.27577711], dtype=np.float32)
    v_in = vis.get_inputs()[0].name
    for p in images:
        im = Image.open(p).convert("RGB").resize((224, 224), Image.Resampling.BICUBIC)
        arr = (np.asarray(im, dtype=np.float32) / 255.0 - mean) / std
        x = np.transpose(arr, (2, 0, 1))[None, ...]
        v_out = vis.run(None, {v_in: x})[0]
        if v_out.ndim == 3:
            v_out = v_out[:, 0, :]
        v_emb = l2_norm(np.asarray(v_out, dtype=np.float32))[0]
        sims = v_emb @ t_emb.T
        idx = np.argsort(-sims)[:top_k]
        results[p.name] = [(tags[j], round(float(sims[j]), 4)) for j in idx]
    return results


def run_siglip2(cache_dir: Path, images: list[Path], tags: list[str], top_k: int = 5):
    repo = "onnx-community/siglip2-base-patch16-224-ONNX"
    vis_p = hf_hub_download(repo_id=repo, filename="onnx/vision_model_quantized.onnx", local_dir=str(cache_dir / "siglip2"))
    txt_p = hf_hub_download(repo_id=repo, filename="onnx/text_model_quantized.onnx", local_dir=str(cache_dir / "siglip2"))
    tok_p = hf_hub_download(repo_id=repo, filename="tokenizer.json", local_dir=str(cache_dir / "siglip2"))
    cfg_p = hf_hub_download(repo_id=repo, filename="config.json", local_dir=str(cache_dir / "siglip2"))

    vis = ort.InferenceSession(vis_p, providers=["CPUExecutionProvider"])
    txt = ort.InferenceSession(txt_p, providers=["CPUExecutionProvider"])
    tok = Tokenizer.from_file(tok_p)

    # SigLIP2 expects fixed length 64 with pad_id=0 (or eos)
    max_len = 64
    input_ids = np.zeros((len(tags), max_len), dtype=np.int64)
    for i, t in enumerate(tags):
        ids = tok.encode(t.lower()).ids[:max_len]
        input_ids[i, : len(ids)] = ids
    t_names = [i.name for i in txt.get_inputs()]
    feed = {"input_ids": input_ids}
    if "attention_mask" in t_names:
        feed["attention_mask"] = (input_ids != 0).astype(np.int64)
    t_outs = txt.run(None, feed)
    # Use pooler_output (last output or 2D output)
    t_vec = next((o for o in reversed(t_outs) if o.ndim == 2), t_outs[0])
    t_emb = l2_norm(np.asarray(t_vec, dtype=np.float32))

    # SigLIP2 normalization: mean=0.5, std=0.5
    mean = np.array([0.5, 0.5, 0.5], dtype=np.float32)
    std = np.array([0.5, 0.5, 0.5], dtype=np.float32)
    v_in = vis.get_inputs()[0].name
    results = {}
    for p in images:
        im = Image.open(p).convert("RGB").resize((224, 224), Image.Resampling.BILINEAR)
        arr = (np.asarray(im, dtype=np.float32) / 255.0 - mean) / std
        x = np.transpose(arr, (2, 0, 1))[None, ...]
        v_outs = vis.run(None, {v_in: x})
        v_vec = next((o for o in reversed(v_outs) if o.ndim == 2), v_outs[0])
        v_emb = l2_norm(np.asarray(v_vec, dtype=np.float32))[0]
        sims = v_emb @ t_emb.T
        idx = np.argsort(-sims)[:top_k]
        results[p.name] = [(tags[j], round(float(sims[j]), 4)) for j in idx]

    txt_size_mb = round(Path(txt_p).stat().st_size / (1024 * 1024), 2)
    vis_size_mb = round(Path(vis_p).stat().st_size / (1024 * 1024), 2)
    return results, vis_size_mb, txt_size_mb


def main():
    ki_dir = Path(os.environ["APPDATA"]) / "io.github.drayprescot.lumenkorn" / "ki"
    img_dir = Path("D:/VSCode/Lumenkorn/TestImages")
    images = sorted(p for p in img_dir.iterdir() if p.suffix.lower() in {".jpg", ".jpeg"})[:6]
    cache_dir = Path(__file__).parent / "models_cache"

    print(f"Testing on {len(images)} real photos...")
    c_en = run_clip(ki_dir, images, TAGS_EN)
    c_de = run_clip(ki_dir, images, TAGS_DE)
    s_en, vsz, tsz = run_siglip2(cache_dir, images, TAGS_EN)
    s_de, _, _ = run_siglip2(cache_dir, images, TAGS_DE)

    lines = [
        "# SigLIP 2 vs. CLIP ViT-B/32 – Zero-Shot-Vergleich (EN & DE)",
        "",
        f"- **SigLIP2-B/16-224 q8 Größe:** Vision `{vsz} MB` + Text `{tsz} MB` = **`{vsz + tsz:.2f} MB`**",
        "",
    ]
    for p in images:
        n = p.name
        lines.append(f"## {n}")
        lines.append(f"- **CLIP (EN):** " + ", ".join(f"{t} ({s})" for t, s in c_en[n]))
        lines.append(f"- **SigLIP2 (EN):** " + ", ".join(f"{t} ({s})" for t, s in s_en[n]))
        lines.append(f"- **CLIP (DE):** " + ", ".join(f"{t} ({s})" for t, s in c_de[n]))
        lines.append(f"- **SigLIP2 (DE):** " + ", ".join(f"{t} ({s})" for t, s in s_de[n]))
        lines.append("")

    out_p = Path(__file__).parent / "outputs" / "siglip2_vs_clip.md"
    out_p.write_text("\n".join(lines), encoding="utf-8")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
