<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { api, type SuperresPlan } from "../lib/api";
  import { lib } from "../lib/store.svelte";
  import { superres } from "../lib/superres.svelte";
  import { dims, estimate, MAX_INPUT_PIXELS, MAX_SOURCE_PIXELS, megapixels } from "../lib/superresReport";
  import { bytes } from "../lib/archiveReport";
  import { t } from "../lib/i18n";

  // Fotos auf doppelte Kantenlänge vergrößern (neue DNG neben dem Original);
  // zugeschnittene nur im Zuschnitt
  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  // Auswahl beim Öffnen festhalten
  const wanted = untrack(() => new Set(ids));
  const photos = $derived(lib.images.filter((i) => wanted.has(i.id) && !i.missing));
  /** Größen vom Backend (Zuschnitt, Drehung); `null` solange sie laden */
  let plans = $state<SuperresPlan[] | null>(null);
  const shown = $derived(plans ? plans.filter((p) => photos.some((i) => i.id === p.id)) : []);
  const fitting = $derived(shown.filter((p) => !p.tooLarge));
  const est = $derived(estimate(shown));
  const single = $derived(shown.length === 1 ? shown[0] : null);
  const name = (id: number) => photos.find((i) => i.id === id)?.fileName ?? "";
  const ready = $derived(!!lib.ai?.upscaleReady);
  /** Das Modell wird geladen; danach geht es von selbst los */
  let waiting = $state(false);
  let seenDownload = $state(false);
  let checking = false;
  let busy = $state(false);
  let confirmBtn = $state<HTMLButtonElement>();

  onMount(async () => {
    try {
      plans = await api.superresPlan([...wanted]);
    } catch (e) {
      lib.notify(String(e), "error");
      onclose();
      return;
    }
    await tick();
    confirmBtn?.focus();
  });

  $effect(() => {
    if (!waiting) return;
    if (lib.aiDownload?.component === "upscale") seenDownload = true;
    if (ready) {
      waiting = false;
      void go();
    } else if (seenDownload && !lib.aiPending("upscale") && !checking) {
      // Download zu Ende: Der neue Status kommt erst nach dem Ereignis – nachfragen
      // statt annehmen. Ist das Modell dann da, geht es oben weiter; sonst kam
      // eine Fehlermeldung vom Store.
      checking = true;
      lib
        .refreshAi()
        .catch(() => {})
        .finally(() => {
          checking = false;
          if (!lib.ai?.upscaleReady) waiting = false;
        });
    }
  });

  async function go() {
    busy = true;
    try {
      if (await superres.start(fitting.map((p) => p.id))) onclose();
    } finally {
      busy = false;
    }
  }

  async function run() {
    if (busy || waiting || !fitting.length) return;
    if (!ready) {
      seenDownload = false;
      waiting = true;
      if (!(await superres.download())) waiting = false;
      return;
    }
    await go();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "F11") return;
    e.stopPropagation();
    if (e.key === "Escape" && !busy) onclose();
  }

  /** „3.000 × 2.000 → 6.000 × 4.000 Pixel (24 MP)“ */
  const sizes = (p: SuperresPlan) =>
    p.before && p.after
      ? t("{before} → {after} Pixel ({mp} MP)", { before: dims(p.before), after: dims(p.after), mp: megapixels(p.after) })
      : t("Größe unbekannt");
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="backdrop" role="presentation" onclick={() => !busy && onclose()}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
  <div class="dialog" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <form
      style="display: contents"
      onsubmit={(e) => {
        e.preventDefault();
        run();
      }}
    >
    <h3>{t("Super-Auflösung")}</h3>

    {#if !plans}
      <p class="meta">{t("Größen werden berechnet …")}</p>
    {:else if single}
      <p>
        {single.cropped
          ? t("Der Zuschnitt von „{name}“ wird auf doppelte Breite und Höhe vergrößert:", { name: name(single.id) })
          : t("„{name}“ wird auf doppelte Breite und Höhe vergrößert:", { name: name(single.id) })}
      </p>
      <p class="size">{sizes(single)}</p>
      {#if single.perspective}
        <p class="meta">{t("Wegen der Perspektivkorrektur wird das ganze Foto vergrößert, der Zuschnitt bleibt änderbar.")}</p>
      {/if}
    {:else}
      <p>
        {t(fitting.length === 1 ? "{n} Foto wird auf doppelte Breite und Höhe vergrößert, zugeschnitten nur der Zuschnitt:" : "{n} Fotos werden auf doppelte Breite und Höhe vergrößert, zugeschnittene nur im Zuschnitt:", { n: fitting.length })}
      </p>
      <ul class="list">
        {#each shown as p (p.id)}
          <li class:skip={p.tooLarge}>
            <span class="file" title={name(p.id)}>{name(p.id)}</span>
            <span class="dim">
              {sizes(p)}{#if p.cropped}{" · "}{t("Zuschnitt")}{:else if p.perspective}{" · "}{t("ganzes Foto (Perspektive)")}{/if}{#if p.tooLarge}{" · "}{t("zu groß")}{/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
    {#if plans}
      <p class="meta">
        {t("Neben jedem Original entsteht eine neue, verlustfreie DNG-Datei „Name-SR.dng“, zusammen etwa {size}. Bei zugeschnittenen Fotos enthält sie nur den Zuschnitt mit etwas Rand. Sie übernimmt Bearbeitung, Bewertung, Schlagworte und Metadaten. Rauschreduzierung, Reparaturen und Objektivkorrektur sind eingerechnet, alles andere bleibt einstellbar. Das Original bleibt unverändert.", { size: bytes(est.bytes) })}
      </p>
      {#if est.cropped}
        <p class="meta">{t("Lichter/Tiefen, Klarheit und Dunst beziehen sich danach auf den Zuschnitt und können etwas anders wirken.")}</p>
      {/if}
      <p class="meta">{t("Je 24-MP-Foto dauert es auf dem Prozessor etwa eine Minute, mit Grafikkarte deutlich kürzer.")}</p>
      {#if est.tooLarge}
        <p class="warn">
          {t(est.tooLarge === 1 ? "{n} Foto ist zu groß und wird ausgelassen (bis {mp} MP nach dem Zuschnitt, Fotos bis {src} MP)." : "{n} Fotos sind zu groß und werden ausgelassen (bis {mp} MP nach dem Zuschnitt, Fotos bis {src} MP).", { n: est.tooLarge, mp: MAX_INPUT_PIXELS / 1e6, src: MAX_SOURCE_PIXELS / 1e6 })}
        </p>
      {/if}
    {/if}
    {#if !ready}
      <p class="box">
        {t("Das Modell (2xNomosUni Compact von Philip Hofmann, Lizenz CC BY 4.0) wird einmalig von Hugging Face geladen, etwa {size}.", { size: bytes(lib.ai?.upscaleDownloadSize ?? 2_406_816) })}
      </p>
    {/if}

    <div class="actions">
      <button type="button" class="btn quiet" onclick={onclose} disabled={busy}>{t("Abbrechen")}</button>
      <button bind:this={confirmBtn} type="submit" class="btn primary" disabled={busy || waiting || !fitting.length}>
        {#if waiting}
          {t("Modell wird geladen …")}
        {:else if !ready}
          {t("Laden und vergrößern")}
        {:else}
          {t(fitting.length === 1 ? "{n} Foto vergrößern" : "{n} Fotos vergrößern", { n: fitting.length })}
        {/if}
      </button>
    </div>
    </form>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.5);
    padding: 16px;
  }
  .dialog {
    width: min(560px, 100%);
    max-height: calc(100vh - 32px);
    overflow: auto;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    padding: 18px;
    display: grid;
    gap: 12px;
  }
  h3 {
    margin: 0;
    font-size: var(--step-1);
    font-weight: 600;
  }
  p {
    margin: 0;
  }
  .size {
    font-size: var(--step-1);
    font-variant-numeric: tabular-nums;
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 180px;
    overflow: auto;
    display: grid;
    gap: 4px;
  }
  .list li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .list .file {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .list .dim {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .list .skip {
    opacity: 0.55;
  }
  .meta {
    color: var(--muted);
  }
  .box {
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--raised);
  }
  .warn {
    color: var(--reject);
    font-size: var(--step--1);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
