<script lang="ts">
  // Reiter „Licht“: neue Lampen ins Foto setzen und das vorhandene Licht
  // abdunkeln. Tiefe und Ausrichtung der Flächen schätzt die KI einmal je Foto
  // (beim ersten „Lampe“); Lampe und beleuchteten Punkt zieht man auf dem Bild.
  import { api, MAX_LIGHTS } from "../lib/api";
  import { dev } from "../lib/develop.svelte";
  import { lib } from "../lib/store.svelte";
  import { locale, t } from "../lib/i18n";
  import { DISTANCE_MAX, DISTANCE_MIN, DISTANCE_SCALE, KELVIN_MAX, KELVIN_MIN, KELVIN_NEUTRAL, lightCss, MIRED_SCALE } from "../lib/lightColor";
  import Icon from "./Icon.svelte";
  import Slider from "./Slider.svelte";

  let renaming = $state<number | null>(null);

  const ready = $derived(!!lib.ai?.relightReady);
  // KI ausgeschaltet: vorhandene Lampen wirken und bleiben einstellbar, nur neue
  // Oberflächen gibt es nicht
  const canRun = $derived(ready && lib.aiOn);
  const rl = $derived(dev.params.relight);
  const hasMap = $derived(!!rl.map);
  const full = $derived(rl.lights.length >= MAX_LIGHTS);
  const active = $derived(dev.activeLight !== null ? (rl.lights[dev.activeLight] ?? null) : null);
  const ev = (v: number) =>
    `${v > 0 ? "+" : ""}${v.toLocaleString(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1, useGrouping: false })} EV`;
  const KELVIN_TRACK = `linear-gradient(to right, ${lightCss(KELVIN_MIN)}, ${lightCss(KELVIN_NEUTRAL)}, ${lightCss(KELVIN_MAX)})`;

  async function download() {
    try {
      await api.aiDownload("relight");
      await lib.refreshAi();
    } catch (e) {
      lib.notify(String(e), "error");
    }
  }

  function setAmbient(v: number) {
    rl.ambient = v;
    dev.schedule();
  }

  function toggle(i: number) {
    const l = rl.lights[i];
    l.enabled = !l.enabled;
    dev.schedule();
    dev.commit();
  }
</script>

<section class="light">
  <header>
    <h4>{t("Licht")} <span class="ki">{t("KI")}</span></h4>
    {#if canRun || hasMap}
      <button
        class="btn small"
        disabled={!dev.ready || dev.relightBusy || full}
        title={full ? t("Höchstens {n} Lampen", { n: MAX_LIGHTS }) : t("Neue Lampe ins Foto setzen")}
        onclick={() => dev.addLight()}
      >
        <Icon name="plus" size={12} /> {t("Lampe")}
      </button>
    {/if}
  </header>

  {#if !lib.aiOn && !hasMap}
    <p class="empty">{t("Die KI ist in den Einstellungen ausgeschaltet.")}</p>
  {:else if !ready && !hasMap}
    <p class="empty">
      {t("Setzt neue Lampen ins Foto, etwa ein Licht von der Seite auf ein Gesicht. Dafür schätzt die KI Tiefe und Ausrichtung der Flächen (MoGe-2).")}
      {t("Benötigt einmalig etwa {n} MB.", { n: Math.round((lib.ai?.relightDownloadSize ?? 140.9e6) / 1e6) })}
    </p>
    <button class="btn small" disabled={lib.aiPending("relight")} onclick={download}>
      {lib.aiDownload?.component === "relight" ? t("Wird geladen …") : lib.aiPending("relight") ? t("Wartet …") : t("Herunterladen")}
    </button>
  {:else if !hasMap}
    <p class="empty">
      {dev.relightBusy
        ? t("Oberfläche wird berechnet …")
        : t("Setze mit „Lampe“ ein neues Licht. Beim ersten Mal schätzt die KI Tiefe und Ausrichtung der Flächen im Foto, das dauert einige Sekunden.")}
    </p>
  {:else}
    <div class="ambient">
      <Slider
        label={t("Vorhandenes Licht")}
        value={rl.ambient}
        min={-5}
        max={0}
        step={0.1}
        decimals={1}
        unit=" EV"
        oninput={setAmbient}
        oncommit={() => dev.commit()}
      />
    </div>

    {#if rl.lights.length}
      <ul class="layers">
        {#each rl.lights as l, i (l.id)}
          <li class:active={dev.activeLight === i} class:off={!l.enabled}>
            <button
              class="eye"
              aria-label={l.enabled ? t("Lampe ausschalten") : t("Lampe einschalten")}
              title={l.enabled ? t("Ausschalten") : t("Einschalten")}
              onclick={() => toggle(i)}
            >
              <span class="dot" style:--c={lightCss(l.kelvin)}></span>
            </button>
            {#if renaming === i}
              <!-- svelte-ignore a11y_autofocus -->
              <input
                type="text"
                value={l.name}
                autofocus
                onkeydown={(e) => { e.stopPropagation(); if (e.key === "Enter") e.currentTarget.blur(); }}
                onblur={(e) => { l.name = e.currentTarget.value.trim() || l.name; renaming = null; dev.commit(); }}
              />
            {:else}
              <button class="name" onclick={() => (dev.activeLight = dev.activeLight === i ? null : i)} ondblclick={() => (renaming = i)} title={t("Doppelklick zum Umbenennen")}>
                {l.name}
                <span class="state">{ev(l.power)}</span>
              </button>
            {/if}
            <button class="icon-btn" aria-label={t("Lampe löschen")} title={t("Lampe löschen")} onclick={() => dev.removeLight(i)}>
              <Icon name="trash" size={13} />
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="empty">{t("Noch keine Lampe – „Vorhandenes Licht“ dunkelt das Foto ab, mit „Lampe“ kommt neues Licht dazu.")}</p>
    {/if}

    {#if active}
      {@const i = dev.activeLight!}
      <div class="detail">
        <Slider label={t("Stärke")} value={active.power} min={-4} max={4} step={0.1} decimals={1} unit=" EV" oninput={(v) => dev.setLight(i, "power", v)} oncommit={() => dev.commit()} />
        <Slider
          label={t("Abstand")}
          value={active.distance}
          min={DISTANCE_MIN}
          max={DISTANCE_MAX}
          step={0.05}
          decimals={2}
          neutral={1}
          unit=" m"
          scale={DISTANCE_SCALE}
          oninput={(v) => dev.setLight(i, "distance", Math.round(v * 100) / 100)}
          oncommit={() => dev.commit()}
        />
        <Slider
          label={t("Farbe")}
          value={active.kelvin}
          min={KELVIN_MIN}
          max={KELVIN_MAX}
          step={50}
          neutral={KELVIN_NEUTRAL}
          unit=" K"
          scale={MIRED_SCALE}
          track={KELVIN_TRACK}
          oninput={(v) => dev.setLight(i, "kelvin", Math.round(v / 50) * 50)}
          oncommit={() => dev.commit()}
        />
        <Slider label={t("Weichheit")} value={active.softness} min={0} max={100} neutral={30} oninput={(v) => dev.setLight(i, "softness", v)} oncommit={() => dev.commit()} />
        <label class="check" title={t("Was zwischen Lampe und Fläche steht, wirft einen Schatten. Mehr Weichheit macht seinen Rand weicher.")}>
          <input
            type="checkbox"
            checked={active.shadows}
            onchange={(e) => {
              dev.setLight(i, "shadows", e.currentTarget.checked);
              dev.commit();
            }}
          />
          {t("Schatten werfen")}
        </label>
        <p class="hint">{t("Auf dem Bild: den Kreis ziehen, um die Lampe zu bewegen, das Kreuz für den beleuchteten Punkt. Ein negativer Abstand stellt die Lampe hinter das Motiv (Gegenlicht).")}</p>
      </div>
    {:else if rl.lights.length}
      <p class="hint">{t("Wähle eine Lampe, um sie einzustellen.")}</p>
    {/if}

    {#if canRun}
      <button
        class="link"
        disabled={dev.relightBusy}
        title={t("Nötig, wenn sich das Foto darunter geändert hat, etwa durch die Objektivkorrektur")}
        onclick={() => dev.computeRelightMap()}
      >
        {dev.relightBusy ? t("Oberfläche wird berechnet …") : t("Oberfläche neu berechnen")}
      </button>
    {/if}
  {/if}
</section>

<style>
  .light {
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h4 {
    margin: 0;
    font-size: var(--step--1);
    font-weight: 600;
    color: var(--muted);
  }
  .ki {
    font-size: 10px;
    color: var(--accent);
    margin-left: 4px;
  }
  .btn.small {
    padding: 3px 8px;
    font-size: var(--step--1);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .ambient {
    margin-top: 10px;
  }
  .layers {
    list-style: none;
    padding: 0;
    margin: 10px 0 0;
    display: grid;
    gap: 2px;
  }
  .layers li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 2px 2px 4px;
    border-radius: var(--radius-s);
  }
  .layers li.active {
    background: var(--raised);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .layers li.off .name {
    color: var(--faint);
  }
  .eye {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1.5px solid var(--c);
    background: var(--c);
  }
  li.off .dot {
    background: transparent;
    border-color: var(--muted);
  }
  .name {
    flex: 1;
    display: flex;
    justify-content: space-between;
    text-align: left;
    padding: 3px 2px;
  }
  .state {
    color: var(--faint);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .layers input {
    flex: 1;
    padding: 2px 6px;
  }
  .empty,
  .hint {
    margin: 8px 0;
    color: var(--faint);
    font-size: var(--step--1);
  }
  .hint {
    color: var(--muted);
  }
  .detail {
    margin-top: 10px;
    display: grid;
    gap: 8px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--step--1);
  }
  .check input {
    accent-color: var(--accent);
  }
  .link {
    margin-top: 6px;
    padding: 0;
    color: var(--faint);
    font-size: 11px;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .link:hover:not(:disabled) {
    color: var(--muted);
  }
</style>
