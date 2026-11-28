<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { lib } from "../lib/store.svelte";
  import { superres } from "../lib/superres.svelte";
  import { estimate, MAX_INPUT_PIXELS } from "../lib/superresReport";
  import { bytes } from "../lib/archiveReport";
  import { num, t } from "../lib/i18n";

  // Fotos auf doppelte Kantenlänge vergrößern (neue DNG neben dem Original)
  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  // Auswahl beim Öffnen festhalten
  const wanted = untrack(() => new Set(ids));
  const photos = $derived(lib.images.filter((i) => wanted.has(i.id) && !i.missing));
  const fitting = $derived(photos.filter((p) => !(p.width && p.height && p.width * p.height > MAX_INPUT_PIXELS)));
  const est = $derived(estimate(photos));
  const single = $derived(photos.length === 1 ? photos[0] : null);
  const ready = $derived(!!lib.ai?.upscaleReady);
  /** Das Modell wird geladen; danach geht es von selbst los */
  let waiting = $state(false);
  let seenDownload = $state(false);
  let checking = false;
  let busy = $state(false);
  let confirmBtn = $state<HTMLButtonElement>();

  onMount(async () => {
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

  const px = (n: number) => num(n);
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="backdrop" role="presentation" onclick={() => !busy && onclose()}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
  <form
    class="dialog"
    onclick={(e) => e.stopPropagation()}
    onsubmit={(e) => {
      e.preventDefault();
      run();
    }}
  >
    <h3>{t("Super-Auflösung")}</h3>

    {#if single && single.width && single.height}
      <p>
        {t("„{name}“ wird auf doppelte Breite und Höhe vergrößert: {w} × {h} → {w2} × {h2} Pixel.", {
          name: single.fileName,
          w: px(single.width),
          h: px(single.height),
          w2: px(single.width * 2),
          h2: px(single.height * 2),
        })}
      </p>
    {:else}
      <p>{t(fitting.length === 1 ? "{n} Foto wird auf doppelte Breite und Höhe vergrößert (viermal so viele Pixel)." : "{n} Fotos werden auf doppelte Breite und Höhe vergrößert (viermal so viele Pixel).", { n: fitting.length })}</p>
    {/if}
    <p class="meta">
      {t("Neben jedem Original entsteht eine neue, verlustfreie DNG-Datei „Name-SR.dng“, zusammen etwa {size}. Sie übernimmt Bearbeitung, Bewertung, Schlagworte und Metadaten. Rauschreduzierung, Reparaturen und Objektivkorrektur sind eingerechnet, alles andere bleibt einstellbar. Das Original bleibt unverändert.", { size: bytes(est.bytes) })}
    </p>
    <p class="meta">{t("Je 24-MP-Foto dauert es auf dem Prozessor etwa eine Minute, mit Grafikkarte deutlich kürzer.")}</p>
    {#if est.tooLarge}
      <p class="warn">
        {t(est.tooLarge === 1 ? "{n} Foto ist größer als {mp} MP und wird ausgelassen." : "{n} Fotos sind größer als {mp} MP und werden ausgelassen.", { n: est.tooLarge, mp: MAX_INPUT_PIXELS / 1e6 })}
      </p>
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
