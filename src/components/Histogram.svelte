<script lang="ts">
  // Histogramm der aktuellen Vorschau. Wird im Browser aus dem gerenderten Bild
  // berechnet – auf einer verkleinerten Kopie, das reicht für die Form völlig.
  // Umschaltbar auf die RGB-Parade (drei Kanäle nebeneinander); die Wahl merkt
  // sich `prefs`.
  import { t, locale } from "../lib/i18n";
  import { loadBins, paradeLayout, paradeRgba, peakOf, type Parade } from "../lib/histogram";
  import { HISTOGRAM_HEIGHT, PARADE_HEIGHT } from "../lib/panes";
  import { prefs, type ScopeMode } from "../lib/prefs.svelte";
  import Splitter from "./Splitter.svelte";

  /** `meta`: Zeile unter dem Histogramm (Bildgröße), rechts daneben der Umschalter */
  let { src, meta = "" }: { src: string | null; meta?: string } = $props();

  let canvas: HTMLCanvasElement;
  let clipLow = $state(0);
  let clipHigh = $state(0);
  /** Breite der Fläche (CSS-Pixel); die Höhe zieht man am unteren Rand */
  let boxW = $state(0);
  const parade = $derived(prefs.scope === "parade");
  const range = $derived(parade ? PARADE_HEIGHT : HISTOGRAM_HEIGHT);
  const height = $derived(parade ? prefs.paradeHeight : prefs.histogramHeight);

  $effect(() => {
    const mode = prefs.scope;
    // In Bildschirmpixeln zeichnen: scharf auch bei Windows-Skalierung
    const dpr = window.devicePixelRatio || 1;
    const w = Math.max(1, Math.round(boxW * dpr));
    const h = Math.max(1, Math.round(height * dpr));
    if (!src || !canvas || boxW <= 0) return;
    let cancelled = false;
    loadBins(src, mode === "parade")
      .then((r) => {
        if (cancelled) return;
        clipLow = r.clipLow;
        clipHigh = r.clipHigh;
        if (mode === "parade" && r.parade) drawParade(r.parade, w, h);
        else draw(r.bins.slice(0, 3), w, h, dpr);
      })
      .catch(() => {});
    return () => (cancelled = true);
  });

  /** Größe nur hier setzen, nicht über Attribute: Jedes Setzen leert die Fläche */
  function resize(w: number, h: number) {
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
  }

  function draw(bins: Uint32Array[], w: number, h: number, dpr: number) {
    resize(w, h);
    const ctx = canvas.getContext("2d")!;
    ctx.clearRect(0, 0, w, h);
    // Spitzen an den Rändern (Ausgebranntes) sollen die Skala nicht plattdrücken.
    const peak = peakOf(...bins);
    ctx.globalCompositeOperation = "lighter";
    const colors = ["rgb(214 72 64 / 0.75)", "rgb(76 186 92 / 0.75)", "rgb(70 120 220 / 0.8)"];
    bins.forEach((b, c) => {
      ctx.beginPath();
      ctx.moveTo(0, h);
      for (let i = 0; i < 256; i++) {
        const v = Math.sqrt(Math.min(1, b[i] / peak)); // Wurzel: flache Bereiche bleiben sichtbar
        ctx.lineTo((i / 255) * w, h - v * (h - 2 * dpr));
      }
      ctx.lineTo(w, h);
      ctx.closePath();
      ctx.fillStyle = colors[c];
      ctx.fill();
    });
    ctx.globalCompositeOperation = "source-over";
  }

  function drawParade(p: Parade, w: number, h: number) {
    const img = paradeRgba(p, paradeLayout(w, h));
    resize(img.width, img.height);
    canvas.getContext("2d")!.putImageData(new ImageData(img.data, img.width, img.height), 0, 0);
  }

  function setHeight(v: number) {
    if (parade) prefs.paradeHeight = v;
    else prefs.histogramHeight = v;
  }

  function setMode(m: ScopeMode) {
    if (prefs.scope === m) return;
    prefs.scope = m;
    prefs.save();
  }

  const pct = (v: number) => (v * 100).toLocaleString(locale, { maximumFractionDigits: 1 });
</script>

<figure>
  <div class="scope" bind:clientWidth={boxW} style:height="{height}px">
    <canvas bind:this={canvas} width="256" height="72" aria-label={parade ? t("RGB-Parade") : t("Histogramm")}></canvas>
    <Splitter
      edge="bottom"
      value={height}
      min={range.min}
      max={range.max}
      def={range.def}
      label={parade ? t("Höhe der Parade") : t("Höhe des Histogramms")}
      onchange={setHeight}
      oncommit={() => prefs.save()}
    />
  </div>
  <div class="clip">
    <span class:warn={clipLow > 0.01} title={t("Anteil reiner Schwarztöne")}>{t("Schwarz {p} %", { p: pct(clipLow) })}</span>
    <span class:warn={clipHigh > 0.01} title={t("Anteil ausgebrannter Lichter")}>{t("Lichter {p} %", { p: pct(clipHigh) })}</span>
  </div>
  <div class="foot">
    <span class="meta">{meta}</span>
    <span class="mode" role="radiogroup" aria-label={t("Darstellung des Histogramms")}>
      <button
        role="radio"
        tabindex={parade ? -1 : 0}
        aria-checked={!parade}
        class:on={!parade}
        title={t("Die drei Farbkanäle übereinander: wie viele Bildpunkte jede Helligkeit hat")}
        onkeydown={(e) => { if (e.key === "ArrowRight" || e.key === "ArrowDown") { e.preventDefault(); setMode("parade"); (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus(); } }}
        onclick={() => setMode("histogram")}>{t("Histogramm")}</button
      >
      <button
        role="radio"
        tabindex={parade ? 0 : -1}
        aria-checked={parade}
        class:on={parade}
        title={t("RGB-Parade: Rot, Grün und Blau nebeneinander. Waagerecht wie im Bild, senkrecht die Helligkeit – so zeigt sich, wo ein Farbstich sitzt.")}
        onkeydown={(e) => { if (e.key === "ArrowLeft" || e.key === "ArrowUp") { e.preventDefault(); setMode("histogram"); (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus(); } }}
        onclick={() => setMode("parade")}>{t("Parade")}</button
      >
    </span>
  </div>
</figure>

<style>
  figure {
    margin: 0;
  }
  .scope {
    position: relative;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    background: var(--bg);
    border-radius: var(--radius-s);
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
