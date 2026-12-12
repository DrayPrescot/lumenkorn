<script lang="ts" module>
  import { mapData, type MapData } from "../lib/slideMap";

  // Kartendaten einmal laden, für alle Ebenen gemeinsam (`$state.raw`:
  // Hunderttausende unveränderliche Koordinaten-Tupel nicht tief proxien)
  let shared = $state.raw<MapData | null>(null);
  let loading = false;
  function ensureData() {
    if (shared || loading) return;
    loading = true;
    mapData()
      .then((d) => (shared = d))
      .catch(() => {})
      .finally(() => (loading = false));
  }
</script>

<script lang="ts">
  // Karte der Diashow in der Bühne (Vorschau und Vollbild): Flug beim
  // Ortswechsel oder alle Orte am Ende.
  import { untrack } from "svelte";
  import { drawMapLeg, drawOverview, type MapLeg, type MapPlace } from "../lib/slideMap";

  /** `font`: CSS-Schriftfamilie der Diashow */
  let { leg, places, p, font }: { leg?: MapLeg; places?: MapPlace[]; p: number; font: string } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let w = $state(0);
  let h = $state(0);
  const style = $derived({ font });
  ensureData();

  $effect(() => {
    const cv = canvas;
    const width = w;
    const height = h;
    const curLeg = leg;
    const curPlaces = places;
    const progress = p;
    const data = shared;
    const curStyle = style;
    if (!cv || !width || !height) return;
    untrack(() => {
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const cw = Math.round(width * dpr);
      const ch = Math.round(height * dpr);
      if (cv.width !== cw || cv.height !== ch) {
        cv.width = cw;
        cv.height = ch;
      }
      const ctx = cv.getContext("2d");
      if (!ctx) return;
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      if (curLeg) drawMapLeg(ctx, cw, ch, curLeg, progress, data, curStyle);
      else if (curPlaces) drawOverview(ctx, cw, ch, curPlaces, progress, data, curStyle);
    });
  });
</script>

<div class="map" bind:clientWidth={w} bind:clientHeight={h}>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .map {
    position: absolute;
    inset: 0;
  }
  canvas {
    width: 100%;
    height: 100%;
    display: block;
  }
</style>
