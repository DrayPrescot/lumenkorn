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
  // Doppelte Dateien: von gleichen Dateien bleibt eine, die anderen gehen wie die Originale
  let removeDuplicates = $state(true);
  const dups = $derived(summary?.duplicates ?? null);
  const removing = $derived(dups && removeDuplicates ? dups.count : 0);
  // Was zu archivieren ist – ohne die Kopien, wenn sie wegfallen
  const counts = $derived(summary && dups && removeDuplicates ? dups.remaining : summary);
  const left = $derived(counts ? counts.raw + counts.jpeg + counts.other : 0);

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
    if (busy || !(left || removing)) return;
    busy = true;
    try {
      if (await archive.start(path, quality, toTrash, removing > 0)) onclose();
    } finally {
      busy = false;
    }
  }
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
    <h3>{t("„{name}“ archivieren", { name })}</h3>

    {#if !summary || !counts}
      <p class="meta">{t("Fotos werden gezählt …")}</p>
    {:else}
      {#if left}
        <p>
          {t(left === 1 ? "{n} Foto, zusammen {size}, wird durch eine stark komprimierte Fassung ersetzt:" : "{n} Fotos, zusammen {size}, werden durch stark komprimierte Fassungen ersetzt:", {
            n: left,
            size: bytes(counts.bytes),
          })}
        </p>
        <ul class="kinds">
          {#if counts.raw}<li>{t("{n} RAW → verlustbehaftetes DNG", { n: counts.raw })}</li>{/if}
          {#if counts.jpeg}<li>{t("{n} JPEG → neu komprimiert", { n: counts.jpeg })}</li>{/if}
          {#if counts.other}<li>{t("{n} PNG, TIFF oder WebP → JPEG", { n: counts.other })}</li>{/if}
        </ul>
        <p class="meta">
          {t("Bewertung, Schlagworte, Personen, Orte und Bearbeitung bleiben, die Bearbeitung lässt sich weiter ändern. Fotos, bei denen es sich nicht lohnt, bleiben, wie sie sind.")}
        </p>
        {#if counts.raw}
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

      {#if dups}
        <fieldset class="dups">
          <legend>{t("Doppelte Dateien")}</legend>
          <label>
            <input type="checkbox" bind:checked={removeDuplicates} />
            <span class="option">
              <span>{t(dups.count === 1 ? "{n} überzählige Kopie entfernen ({size})" : "{n} überzählige Kopien entfernen ({size})", { n: dups.count, size: bytes(dups.bytes) })}</span>
              <small>{t("Von Dateien mit genau gleichem Inhalt bleibt eine, mit Bewertung, Markierung und Schlagworten aller Kopien. Die anderen verschwinden aus ihrem Ordner und aus dem Katalog.")}</small>
            </span>
          </label>
          <details>
            <summary>{t("Welche Dateien?")}</summary>
            <ul class="dup-list">
              {#each dups.files as f, i (i)}
                <li><span class="gone">{f.remove}</span> <span class="keep">{t("bleibt: {path}", { path: f.keep })}</span></li>
              {/each}
              {#if dups.count > dups.files.length}
                <li class="keep">{t("… und {n} weitere", { n: dups.count - dups.files.length })}</li>
              {/if}
            </ul>
          </details>
        </fieldset>
      {/if}

      {#if left}
        <fieldset class="quality">
          <legend>{t("Kompression")}</legend>
          {#each QUALITIES as q (q.value)}
            <label>
              <input type="radio" bind:group={quality} value={q.value} />
              <span class="option">
                <span class="row"><span>{q.label}</span><span class="est">{estimateText(counts.bytes, counts.estimate[q.value])}</span></span>
                <small>{q.hint}</small>
              </span>
            </label>
          {/each}
          <small>{t("Geschätzt nach Bildgröße; je nach Kamera und Motiv kann es deutlich abweichen.")}</small>
        </fieldset>
      {/if}

      {#if left || removing}
        <fieldset class="originals">
          <legend>{left && removing ? t("Originale und Kopien") : left ? t("Originale") : t("Kopien")}</legend>
          {#if summary.trashSupported}
            <label><input type="radio" bind:group={toTrash} value={true} /> {t("In den Papierkorb verschieben")}</label>
          {/if}
          <label><input type="radio" bind:group={toTrash} value={false} /> {t("Endgültig löschen")}</label>
        </fieldset>
        {#if toTrash}
          <p class="meta">{t("Der Platz wird erst frei, wenn der Papierkorb geleert ist. Auf Netzlaufwerken gibt es oft keinen Papierkorb.")}</p>
        {:else}
          <p class="warn">{t("Endgültig gelöschte Dateien lassen sich nicht wiederherstellen.")}</p>
        {/if}
      {/if}
    {/if}

    <div class="actions">
      <button type="button" class="btn quiet" onclick={onclose} disabled={busy}>{left || removing ? t("Abbrechen") : t("Schließen")}</button>
      {#if left || removing}
        <button bind:this={confirmBtn} type="submit" class="btn primary" disabled={busy || !summary}>
          {#if left}
            {t(left === 1 ? "{n} Foto archivieren" : "{n} Fotos archivieren", { n: left })}
          {:else}
            {t(removing === 1 ? "{n} Kopie entfernen" : "{n} Kopien entfernen", { n: removing })}
          {/if}
        </button>
      {/if}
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
  input[type="radio"],
  input[type="checkbox"] {
    accent-color: var(--accent);
    margin-top: 3px;
  }
  .dups {
    display: grid;
    gap: 6px;
  }
  details summary {
    cursor: pointer;
    color: var(--muted);
    font-size: var(--step--1);
  }
  .dup-list {
    margin: 6px 0 0;
    padding: 0 0 0 20px;
    max-height: 160px;
    overflow: auto;
    display: grid;
    gap: 2px;
    font-size: var(--step--1);
    overflow-wrap: anywhere;
  }
  .keep {
    color: var(--faint);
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
