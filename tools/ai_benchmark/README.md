# Lumenkorn AI Model Benchmark Pipeline

Vergleicht die in Lumenkorn installierten ONNX-Modelle gegen neuere Open-Source-Alternativen (MIT / Apache 2.0) hinsichtlich:
- **Größe auf Festplatte** (MB)
- **Ladezeit** (ms)
- **Speicherbedarf** (RSS-Delta in MB)
- **Inferenz-Latenz** (Ø / Median / Min in ms auf CPUExecutionProvider)
- **Ergebnis-Metriken** (Masken-Kantenschärfe & IoU, Embedding-Cosine-Trennung, PSNR bei Denoise/Upscale) plus visuelle Side-by-Side-PNGs in `outputs/`.

## Ausführen

```powershell
python -m venv tools/ai_benchmark/.venv
tools/ai_benchmark/.venv/Scripts/pip install onnxruntime numpy pillow psutil huggingface_hub
tools/ai_benchmark/.venv/Scripts/python tools/ai_benchmark/benchmark.py `
  --images "D:/VSCode/Lumenkorn/TestImages" `
  --download-candidates
```

Die Ausgaben landen in `tools/ai_benchmark/outputs/benchmark_report.md` und `benchmark_results.json`.
