<script lang="ts">
  import { onMount, tick } from "svelte";
  import { api, type ArchiveQuality, type ArchiveSummary } from "../lib/api";
  import { archive, bytes, savedPercent } from "../lib/archive.svelte";
  import { estimateText } from "../lib/archiveReport";
  import { lib } from "../lib/store.svelte";
  import { t } from "../lib/i18n";

  // Fotos eines Ordners (samt Unterordnern) stark komprimiert ersetzen
  let { path, name, onclose }: { path: string; name: string; onclose: () => void } = $props();

  let summary = $state<ArchiveSummary | null>(null);
  let quality = $state<ArchiveQuality>("balanced");
  let toTrash = $state(true);
  let busy = $state(false);
  let confirmBtn = $state<HTMLButtonElement>();
  const left = $derived(summary ? summary.raw + summary.jpeg + summary.other : 0);

  // Stärke der Kompression: gering = beste Qualität, stark = kleinste Dateien
  const QUALITIES: { value: ArchiveQuality; label: string; hint: string }[] = [
    { value: "high", label: t("Gering"), hint: t("Kaum Unterschied zum Original") },
    { value: "balanced", label: t("Mittel (empfohlen)"), hint: t("Für das Auge gleich, deutlich kleiner") },
    { value: "small", label: t("Stark"), hint: t("Am kleinsten, in feinen Verläufen bei genauem Hinsehen sichtbar") },
  ];

  onMount(async () => {
    try {
      // Props beim Öffnen festhalten: Der Dialog gilt diesem einen Ordner
      summary = await api.archiveSummary(path);
      if (!summary.trashSupported) toTrash = false;
    } catch (e) {
      lib.notify(String(e), "error");
      onclose();
      return;
    }
    await tick(); // Knopf ist erst nach dem Laden aktiv und fokussierbar
    confirmBtn?.focus();
  });

  // Solange der Dialog offen ist, erreichen Tasten die Ansichten dahinter nicht
  function onkeydown(e: KeyboardEvent) {
    if (e.key === "F11") return; // Vollbild bleibt auch bei offenem Dialog erreichbar
    e.stopPropagation();
    if (e.key === "Escape" && !busy) onclose();
  }

  async function run() {
    if (busy || !left) return;
    busy = true;
    try {
      if (await archive.start(path, quality, toTrash)) onclose();
    } finally {
      busy = false;
    }
  }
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
    <h3>{t("„{name}“ archivieren", { name })}</h3>

    {#if !summary}
      <p class="meta">{t("Fotos werden gezählt …")}</p>
    {:else}
      {#if left}
        <p>
          {t(left === 1 ? "{n} Foto, zusammen {size}, wird durch eine stark komprimierte Fassung ersetzt:" : "{n} Fotos, zusammen {size}, werden durch stark komprimierte Fassungen ersetzt:", {
            n: left,
            size: bytes(summary.bytes),
          })}
        </p>
        <ul class="kinds">
          {#if summary.raw}<li>{t("{n} RAW → verlustbehaftetes DNG", { n: summary.raw })}</li>{/if}
          {#if summary.jpeg}<li>{t("{n} JPEG → neu komprimiert", { n: summary.jpeg })}</li>{/if}
          {#if summary.other}<li>{t("{n} PNG, TIFF oder WebP → JPEG", { n: summary.other })}</li>{/if}
        </ul>
        <p class="meta">
          {t("Bewertung, Schlagworte, Personen, Orte und Bearbeitung bleiben, die Bearbeitung lässt sich weiter ändern. Fotos, bei denen es sich nicht lohnt, bleiben, wie sie sind.")}
        </p>
        {#if summary.raw}
          <p class="meta">
            {t("Archivierte RAWs haben 8 Bit je Farbe statt 12 bis 14: Belichtung und Lichter lassen sich weiter gut korrigieren, sehr dunkle Bereiche vertragen aber weniger Aufhellen.")}
          </p>
        {/if}
      {:else}
        <p>{t("In diesem Ordner gibt es nichts mehr zu archivieren.")}</p>
      {/if}
      {#if summary.archived}
        <p class="meta">
          {t(summary.archived === 1 ? "{n} Foto ist schon archiviert ({before} → {after}, {percent} % kleiner)." : "{n} Fotos sind schon archiviert ({before} → {after}, {percent} % kleiner).", {
            n: summary.archived,
            before: bytes(summary.archivedBefore),
            after: bytes(summary.archivedAfter),
            percent: savedPercent(summary.archivedBefore, summary.archivedAfter),
          })}
        </p>
      {/if}

      {#if left}
        <fieldset class="quality">
          <legend>{t("Kompression")}</legend>
          {#each QUALITIES as q (q.value)}
            <label>
              <input type="radio" bind:group={quality} value={q.value} />
              <span class="option">
                <span class="row"><span>{q.label}</span><span class="est">{estimateText(summary.bytes, summary.estimate[q.value])}</span></span>
                <small>{q.hint}</small>
              </span>
            </label>
          {/each}
          <small>{t("Geschätzt nach Bildgröße; je nach Kamera und Motiv kann es deutlich abweichen.")}</small>
        </fieldset>

        <fieldset class="originals">
          <legend>{t("Originale")}</legend>
          {#if summary.trashSupported}
            <label><input type="radio" bind:group={toTrash} value={true} /> {t("In den Papierkorb verschieben")}</label>
          {/if}
          <label><input type="radio" bind:group={toTrash} value={false} /> {t("Endgültig löschen")}</label>
        </fieldset>
        {#if toTrash}
          <p class="meta">{t("Der Platz wird erst frei, wenn der Papierkorb geleert ist. Auf Netzlaufwerken gibt es oft keinen Papierkorb.")}</p>
        {:else}
          <p class="warn">{t("Endgültig gelöschte Originale lassen sich nicht wiederherstellen.")}</p>
        {/if}
      {/if}
    {/if}

    <div class="actions">
      <button type="button" class="btn quiet" onclick={onclose} disabled={busy}>{left ? t("Abbrechen") : t("Schließen")}</button>
      {#if left}
        <button bind:this={confirmBtn} type="submit" class="btn primary" disabled={busy || !summary}>
          {t(left === 1 ? "{n} Foto archivieren" : "{n} Fotos archivieren", { n: left })}
        </button>
      {/if}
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
    width: min(580px, 100%);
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
  .kinds {
    margin: 0;
    padding-left: 20px;
    display: grid;
    gap: 2px;
  }
  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
    display: flex;
    gap: 8px 16px;
    flex-wrap: wrap;
  }
  legend {
    padding: 0;
    margin-bottom: 6px;
    color: var(--muted);
    font-size: var(--step--1);
  }
  .quality {
    display: grid;
    gap: 6px;
  }
  label {
    display: inline-flex;
    align-items: flex-start;
    gap: 6px;
  }
  label .option {
    display: grid;
    flex: 1;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .est {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  small {
    color: var(--faint);
    font-size: var(--step--1);
  }
  input[type="radio"] {
    accent-color: var(--accent);
    margin-top: 3px;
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
