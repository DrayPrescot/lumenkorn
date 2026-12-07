<script lang="ts">
  // Lampen der Neubelichtung auf dem Bild: Kreis = Lampe, Kreuz = beleuchteter
  // Punkt. Beides lebt wie Masken in Koordinaten des aufrechten Originals; die
  // Lampe darf außerhalb des Bildes stehen (−1…2), der Punkt nicht.
  import type { Light } from "../lib/api";
  import { dev } from "../lib/develop.svelte";
  import { t } from "../lib/i18n";
  import { lightCss } from "../lib/lightColor";
  import { containRect, cropToFrame, frameToCrop, frameToSource, sourceToFrame } from "../lib/frame";

  let {
    stageW,
    stageH,
    imgW,
    imgH,
    view = null,
  }: {
    stageW: number;
    stageH: number;
    imgW: number;
    imgH: number;
    /** Lage des Bildes beim Zoomen (ZoomView), sonst eingepasst */
    view?: { x: number; y: number; w: number; h: number } | null;
  } = $props();

  const rect = $derived(view ?? containRect(stageW, stageH, imgW, imgH));
  const src = $derived<[number, number]>([dev.fullSize[0] || 1, dev.fullSize[1] || 1]);
  const lights = $derived(dev.params.relight.lights);

  function toStage(sx: number, sy: number): [number, number] {
    const [fx, fy] = sourceToFrame(dev.params, src, sx, sy);
    const [x, y] = frameToCrop(dev.params, fx, fy);
    return [rect.x + x * rect.w, rect.y + y * rect.h];
  }

  function toSource(px: number, py: number): [number, number] {
    const [fx, fy] = cropToFrame(dev.params, (px - rect.x) / rect.w, (py - rect.y) / rect.h);
    return frameToSource(dev.params, src, fx, fy);
  }

  /** Steht die Lampe außerhalb der Bühne, zeigt der Kreis am Rand dorthin */
  const PAD = 12;
  function onStage([x, y]: [number, number]): { p: [number, number]; out: boolean } {
    const cx = Math.min(stageW - PAD, Math.max(PAD, x));
    const cy = Math.min(stageH - PAD, Math.max(PAD, y));
    return { p: [cx, cy], out: cx !== x || cy !== y };
  }

  let svg: SVGSVGElement;
  let drag: { index: number; what: "lamp" | "target"; grab: [number, number] } | null = null;

  function local(e: PointerEvent): [number, number] {
    const r = svg.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  function start(e: PointerEvent, index: number, what: "lamp" | "target", at: [number, number]) {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    dev.activeLight = index;
    // Abstand zwischen Mauszeiger und Mitte des Griffs beibehalten
    const [px, py] = local(e);
    drag = { index, what, grab: [at[0] - px, at[1] - py] };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }

  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

  function onmove(e: PointerEvent) {
    if (!drag) return;
    const [px, py] = local(e);
    const [sx, sy] = toSource(px + drag.grab[0], py + drag.grab[1]);
    const l: Light | undefined = lights[drag.index];
    if (!l) return;
    if (drag.what === "lamp") {
      l.x = clamp(sx, -1, 2);
      l.y = clamp(sy, -1, 2);
    } else {
      l.targetX = clamp(sx, 0, 1);
      l.targetY = clamp(sy, 0, 1);
    }
    // Live rendern; den Verlaufsschritt legt erst das Loslassen an
    dev.schedule();
  }

  function onup(e: PointerEvent) {
    if (!drag) return;
    drag = null;
    const el = e.currentTarget as Element;
    if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
    dev.commit();
  }
</script>

<svg bind:this={svg} class="overlay" width={stageW} height={stageH} role="application" aria-label={t("Lampen")}>
  {#each lights as l, i (l.id)}
    {@const target = toStage(l.targetX, l.targetY)}
    {@const lamp = onStage(toStage(l.x, l.y))}
    {@const sel = dev.activeLight === i}
    <g class="light" class:sel class:off={!l.enabled}>
      <line class="beam" x1={lamp.p[0]} y1={lamp.p[1]} x2={target[0]} y2={target[1]} />
      <g
        class="target"
        role="presentation"
        onpointerdown={(e) => start(e, i, "target", target)}
        onpointermove={onmove}
        onpointerup={onup}
        onpointercancel={onup}
      >
        <circle class="hit" cx={target[0]} cy={target[1]} r="11" />
        <line x1={target[0] - 7} y1={target[1]} x2={target[0] + 7} y2={target[1]} />
        <line x1={target[0]} y1={target[1] - 7} x2={target[0]} y2={target[1] + 7} />
      </g>
      <circle
        class="lamp"
        class:out={lamp.out}
        cx={lamp.p[0]}
        cy={lamp.p[1]}
        r={sel ? 10 : 8}
        style:--c={lightCss(l.kelvin)}
        role="presentation"
        onpointerdown={(e) => start(e, i, "lamp", lamp.p)}
        onpointermove={onmove}
        onpointerup={onup}
        onpointercancel={onup}
      >
        <title>{l.name}</title>
      </circle>
    </g>
  {/each}
</svg>

<style>
  /* Nur die Griffe fangen die Maus; daneben verschiebt Ziehen das gezoomte Bild */
  .overlay {
    position: absolute;
    inset: 0;
    pointer-events: none;
    touch-action: none;
  }
  .beam {
    stroke: #fff;
    stroke-width: 1;
    stroke-dasharray: 4 4;
    opacity: 0.7;
    filter: drop-shadow(0 0 1px rgb(0 0 0 / 0.9));
  }
  .target {
    pointer-events: all;
    cursor: move;
  }
  .target .hit {
    fill: transparent;
  }
  .target line {
    stroke: #fff;
    stroke-width: 2;
    filter: drop-shadow(0 0 1px rgb(0 0 0 / 0.9));
  }
  .lamp {
    pointer-events: all;
    cursor: grab;
    fill: var(--c);
    stroke: rgb(0 0 0 / 0.6);
    stroke-width: 1;
    filter: drop-shadow(0 0 3px rgb(0 0 0 / 0.7));
  }
  .sel .lamp {
    stroke: var(--accent);
    stroke-width: 2.5;
  }
  .sel .target line {
    stroke: var(--accent);
  }
  .lamp.out {
    stroke-dasharray: 3 2;
  }
  .off .lamp {
    fill: transparent;
    stroke: #fff;
  }
  .off .beam,
  .off .target {
    opacity: 0.4;
  }
</style>
