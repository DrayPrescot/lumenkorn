<script lang="ts">
  // Ziehgriff am Rand eines Teilfensters: ändert seine Breite (Griff links oder
  // rechts) bzw. Höhe (Griff unten). Doppelklick stellt den Standard wieder her,
  // mit der Tastatur geht es über die Pfeiltasten. Das Teilfenster braucht
  // `position: relative`.
  import { t } from "../lib/i18n";
  import { KEY_STEP } from "../lib/panes";

  let {
    value,
    min,
    max,
    def,
    edge,
    label,
    onchange,
    oncommit,
  }: {
    value: number;
    min: number;
    max: number;
    def: number;
    /** Wo der Griff am Teilfenster sitzt */
    edge: "left" | "right" | "bottom";
    label: string;
    /** Laufend beim Ziehen */
    onchange: (v: number) => void;
    /** Am Ende (Loslassen, Doppelklick, Taste): speichern */
    oncommit: () => void;
  } = $props();

  const vertical = $derived(edge !== "bottom");
  // Griff links: Ziehen nach links macht breiter
  const sign = $derived(edge === "left" ? -1 : 1);
  let start = $state<{ pos: number; value: number } | null>(null);

  const clamp = (v: number) => Math.round(Math.min(max, Math.max(min, v)));

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    // Kein Fokus beim Klicken (sonst landen die Pfeiltasten für den
    // Filmstreifen hier) und kein Markieren von Text beim Ziehen
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    start = { pos: vertical ? e.clientX : e.clientY, value };
  }

  function move(e: PointerEvent) {
    if (!start) return;
    const v = clamp(start.value + sign * ((vertical ? e.clientX : e.clientY) - start.pos));
    if (v !== value) onchange(v);
  }

  function up() {
    if (!start) return;
    start = null;
    oncommit();
  }

  function reset() {
    onchange(clamp(def));
    oncommit();
  }

  function key(e: KeyboardEvent) {
    const grow = vertical ? (edge === "left" ? "ArrowLeft" : "ArrowRight") : "ArrowDown";
    const shrink = vertical ? (edge === "left" ? "ArrowRight" : "ArrowLeft") : "ArrowUp";
    const v = e.key === grow ? value + KEY_STEP : e.key === shrink ? value - KEY_STEP : e.key === "Home" ? min : e.key === "End" ? max : null;
    if (v === null) return;
    e.preventDefault();
    // Nicht an die Tastenkürzel des Fensters weiterreichen (Pfeile blättern sonst)
    e.stopPropagation();
    onchange(clamp(v));
    oncommit();
  }
</script>

<!-- Fokussierbarer Separator mit Wert ist laut WAI-ARIA bedienbar (Window Splitter), Svelte kennt das nicht -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="splitter {edge}"
  class:active={start !== null}
  role="separator"
  tabindex="0"
  aria-orientation={vertical ? "vertical" : "horizontal"}
  aria-valuenow={value}
  aria-valuemin={min}
  aria-valuemax={max}
  aria-label={label}
  title={t("Ziehen ändert die Größe, Doppelklick stellt sie zurück")}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  ondblclick={reset}
  onkeydown={key}
></div>

<style>
  .splitter {
    position: absolute;
    z-index: 6;
    touch-action: none;
  }
  .splitter:focus {
    outline: none;
  }
  .left,
  .right {
    top: 0;
    bottom: 0;
    width: 8px;
    cursor: col-resize;
  }
  .left {
    left: -4px;
  }
  .right {
    right: -4px;
  }
  .bottom {
    left: 0;
    right: 0;
    bottom: -5px;
    height: 8px;
    cursor: row-resize;
  }
  /* Sichtbare Linie nur beim Darüberfahren, Ziehen und mit Tastaturfokus */
  .splitter::after {
    content: "";
    position: absolute;
    background: var(--accent);
    opacity: 0;
    transition: opacity 0.12s;
  }
  .left::after,
  .right::after {
    top: 0;
    bottom: 0;
    left: 3px;
    width: 2px;
  }
  .bottom::after {
    left: 0;
    right: 0;
    top: 3px;
    height: 2px;
  }
  .splitter:hover::after,
  .splitter.active::after,
  .splitter:focus-visible::after {
    opacity: 0.7;
  }
  /* Schmale Fenster: Leisten liegen dann über der Bildfläche */
  @media (max-width: 800px) {
    .left,
    .right {
      display: none;
    }
  }
</style>
