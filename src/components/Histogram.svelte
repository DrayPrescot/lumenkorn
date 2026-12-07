<script lang="ts">
  // Histogramm der aktuellen Vorschau. Wird im Browser aus dem gerenderten Bild
  // berechnet – auf einer verkleinerten Kopie, das reicht für die Form völlig.
  // Umschaltbar auf die RGB-Parade (drei Kanäle nebeneinander); die Wahl merkt
  // sich `prefs`.
  import { t, locale } from "../lib/i18n";
  import { loadBins, paradeRgba, peakOf, type Parade } from "../lib/histogram";
  import { prefs, type ScopeMode } from "../lib/prefs.svelte";

  /** `meta`: Zeile unter dem Histogramm (Bildgröße), rechts daneben der Umschalter */
  let { src, meta = "" }: { src: string | null; meta?: string } = $props();

  let canvas: HTMLCanvasElement;
  let clipLow = $state(0);
  let clipHigh = $state(0);
  const W = 256;
  const H = 72;
  const parade = $derived(prefs.scope === "parade");

  $effect(() => {
    const mode = prefs.scope;
    if (!src || !canvas) return;
    let cancelled = false;
    loadBins(src, mode === "parade")
      .then((r) => {
        if (cancelled) return;
        clipLow = r.clipLow;
        clipHigh = r.clipHigh;
        if (mode === "parade" && r.parade) drawParade(r.parade);
        else draw(r.bins.slice(0, 3));
      })
      .catch(() => {});
    return () => (cancelled = true);
  });

  function draw(bins: Uint32Array[]) {
    // Größe nur hier setzen, nicht über Attribute: Jedes Setzen leert die Fläche
    if (canvas.width !== W || canvas.height !== H) [canvas.width, canvas.height] = [W, H];
    const ctx = canvas.getContext("2d")!;
    ctx.clearRect(0, 0, W, H);
    // Spitzen an den Rändern (Ausgebranntes) sollen die Skala nicht plattdrücken.
    const peak = peakOf(...bins);
    ctx.globalCompositeOperation = "lighter";
    const colors = ["rgb(214 72 64 / 0.75)", "rgb(76 186 92 / 0.75)", "rgb(70 120 220 / 0.8)"];
    bins.forEach((b, c) => {
      ctx.beginPath();
      ctx.moveTo(0, H);
      for (let i = 0; i < 256; i++) {
        const v = Math.sqrt(Math.min(1, b[i] / peak)); // Wurzel: flache Bereiche bleiben sichtbar
        ctx.lineTo(i, H - v * (H - 2));
      }
      ctx.lineTo(255, H);
      ctx.closePath();
      ctx.fillStyle = colors[c];
      ctx.fill();
    });
    ctx.globalCompositeOperation = "source-over";
  }

  function drawParade(p: Parade) {
    const img = paradeRgba(p);
    if (canvas.width !== img.width || canvas.height !== img.height) {
      [canvas.width, canvas.height] = [img.width, img.height];
    }
    canvas.getContext("2d")!.putImageData(new ImageData(img.data, img.width, img.height), 0, 0);
  }

  function setMode(m: ScopeMode) {
    if (prefs.scope === m) return;
    prefs.scope = m;
    prefs.save();
  }

  const pct = (v: number) => (v * 100).toLocaleString(locale, { maximumFractionDigits: 1 });
</script>

<figure>
  <canvas
    bind:this={canvas}
    class:parade
    width={W}
    height={H}
    aria-label={parade ? t("RGB-Parade") : t("Histogramm")}
  ></canvas>
  <div class="clip">
    <span class:warn={clipLow > 0.01} title={t("Anteil reiner Schwarztöne")}>{t("Schwarz {p} %", { p: pct(clipLow) })}</span>
    <span class:warn={clipHigh > 0.01} title={t("Anteil ausgebrannter Lichter")}>{t("Lichter {p} %", { p: pct(clipHigh) })}</span>
  </div>
  <div class="foot">
    <span class="meta">{meta}</span>
    <span class="mode" role="radiogroup" aria-label={t("Darstellung des Histogramms")}>
      <button
        role="radio"
        tabindex="-1"
        aria-checked={!parade}
        class:on={!parade}
        title={t("Die drei Farbkanäle übereinander: wie viele Bildpunkte jede Helligkeit hat")}
        onclick={() => setMode("histogram")}>{t("Histogramm")}</button
      >
      <button
        role="radio"
        tabindex="-1"
        aria-checked={parade}
        class:on={parade}
        title={t("RGB-Parade: Rot, Grün und Blau nebeneinander. Waagerecht wie im Bild, senkrecht die Helligkeit – so zeigt sich, wo ein Farbstich sitzt.")}
        onclick={() => setMode("parade")}>{t("Parade")}</button
      >
    </span>
  </div>
</figure>

<style>
  figure {
    margin: 0;
  }
  canvas {
    display: block;
    width: 100%;
    height: 72px;
    background: var(--bg);
    border-radius: var(--radius-s);
  }
  canvas.parade {
    height: 96px;
  }
  .clip {
    display: flex;
    justify-content: space-between;
    margin-top: 4px;
    font-size: 11px;
    color: var(--faint);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 6px;
  }
  .meta {
    color: var(--faint);
    font-size: var(--step--1);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .warn {
    color: var(--accent);
  }
  .mode {
    display: flex;
    gap: 2px;
  }
  .mode button {
    padding: 1px 6px;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    font-size: 11px;
    color: var(--faint);
  }
  .mode button:hover {
    color: var(--muted);
  }
  .mode button.on {
    color: var(--text);
    border-color: var(--line);
    background: var(--raised);
  }
</style>
