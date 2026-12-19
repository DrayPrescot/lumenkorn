<script lang="ts">
  import { isTyping } from "./lib/keys";
  import { keymap } from "./lib/keymap.svelte";
  import { onMount } from "svelte";
  import Grid from "./components/Grid.svelte";
  import InfoPanel from "./components/InfoPanel.svelte";
  import Loupe from "./components/Loupe.svelte";
  import Compare from "./components/Compare.svelte";
  import PeopleView from "./components/PeopleView.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Toolbar from "./components/Toolbar.svelte";
  import DevelopView from "./components/DevelopView.svelte";
  import DevelopPanel from "./components/DevelopPanel.svelte";
  import ExportDialog from "./components/ExportDialog.svelte";
  import DeleteRejectedDialog from "./components/DeleteRejectedDialog.svelte";
  import RenameDialog from "./components/RenameDialog.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import MergeDialog from "./components/MergeDialog.svelte";
  import ImportDialog from "./components/ImportDialog.svelte";
  import UpdateDialog from "./components/UpdateDialog.svelte";
  import GpuPromptDialog from "./components/GpuPromptDialog.svelte";
  import CatalogTooNew from "./components/CatalogTooNew.svelte";
  import PresetDialog from "./components/PresetDialog.svelte";
  import AlbumDialog from "./components/AlbumDialog.svelte";
  import CullDialog from "./components/CullDialog.svelte";
  import ArchiveDialog from "./components/ArchiveDialog.svelte";
  import SuperresDialog from "./components/SuperresDialog.svelte";
  import AlbumView from "./components/AlbumView.svelte";
  import SlideshowDialog from "./components/SlideshowDialog.svelte";
  import SlideshowView from "./components/SlideshowView.svelte";
  import SlideshowPlayer from "./components/SlideshowPlayer.svelte";
  import StatsView from "./components/StatsView.svelte";
  import Splitter from "./components/Splitter.svelte";
  import { prefs } from "./lib/prefs.svelte";
  import { DEVELOP, INFO, SIDEBAR, panelWidths } from "./lib/panes";
  import { album } from "./lib/album.svelte";
  import { migrateLocalDocs } from "./lib/docs";
  import { slideshow } from "./lib/slideshow.svelte";
  import { api, isTauri, type ImageSummary } from "./lib/api";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { dev } from "./lib/develop.svelte";
  import { lib } from "./lib/store.svelte";
  import { originals } from "./lib/originals.svelte";
  import { archive } from "./lib/archive.svelte";
  import { superres } from "./lib/superres.svelte";
  import { t } from "./lib/i18n";

  let sidebarOpen = $state(false); // nur schmale Bildschirme
  let infoOpen = $state(typeof window !== "undefined" ? window.innerWidth > 1100 : true);
  let winW = $state(typeof window !== "undefined" ? window.innerWidth : 1600);

  // Rechte Leiste: im Entwickeln-Modus die Bearbeitung, sonst (wenn offen) die Infos
  const developing = $derived(lib.mode === "develop");
  const panelShown = $derived(
    lib.mode === "develop" || (infoOpen && lib.view !== "album" && lib.view !== "slideshow" && lib.view !== "stats"),
  );
  // Breiten zum Ziehen: Seitenleiste und rechte Leiste (je Modus eigene Breite)
  const widths = $derived(
    panelWidths(winW, prefs.sidebarWidth, developing ? prefs.developWidth : prefs.infoWidth, developing ? DEVELOP : INFO, panelShown),
  );
  const setPanel = (v: number) => (developing ? (prefs.developWidth = v) : (prefs.infoWidth = v));
  let exportIds = $state<number[] | null>(null);

  function openExport() {
    const ids = lib.targets();
    if (ids.length) exportIds = ids;
    else lib.notify(t("Wähle zuerst Fotos zum Exportieren aus."));
  }

  let renameIds = $state<number[] | null>(null);

  function openRename() {
    // Reihenfolge wie in der Ansicht (für die Nummerierung „nach Ansicht“)
    const want = new Set(lib.targets());
    const ids = lib.images.filter((i) => want.has(i.id)).map((i) => i.id);
    if (ids.length) renameIds = ids;
    else lib.notify(t("Wähle zuerst Fotos zum Umbenennen aus."));
  }

  let deleteImages = $state<ImageSummary[] | null>(null);

  function openDeleteRejected() {
    if (lib.rejectedCount) deleteImages = lib.rejectedList();
    else lib.notify(t("In dieser Ansicht sind keine Fotos abgelehnt ({key}).", { key: keymap.hint("reject") }));
  }

  // Gesicherte Originale („Bearbeitung ins Original übernehmen“ im Export) löschen
  let deleteOriginals = $state<ImageSummary[] | null>(null);

  function openDeleteOriginals() {
    if (originals.count) deleteOriginals = originals.list();
  }

  // Beim Verlassen des Entwickeln-Modus offene Änderungen speichern.
  $effect(() => {
    if (lib.mode !== "develop") dev.close();
  });

  /** Katalog von einer neueren Version: nur das Update anbieten */
  let tooNew = $state<string | null>(null);

  // Beim Schließen des Fensters ausstehende Bearbeitung sichern. Tauri wartet
  // auf den Handler und zerstört das Fenster danach selbst (destroy).
  onMount(() => {
    if (!isTauri) return;
    let unlisten: (() => void) | undefined;
    let gone = false;
    getCurrentWindow()
      .onCloseRequested(async (event) => {
        let saved = false;
        try {
          saved = await Promise.race([
            Promise.all([dev.flushForClose(), album.flush(), slideshow.flush()]).then((r) => r.every(Boolean)),
            new Promise<boolean>((r) => setTimeout(() => r(false), 5000)),
          ]);
        } catch (e) {
          console.error("Speichern beim Schließen fehlgeschlagen", e);
        }
        // Gescheitertes Speichern nicht stillschweigend verwerfen
        if (!saved && !confirm(t("Nicht alle Änderungen ließen sich speichern (Bearbeitung, Album oder Diashow). Trotzdem schließen? Sie gehen dann verloren."))) {
          event.preventDefault();
        }
      })
      .then((u) => (gone ? u() : (unlisten = u)))
      .catch((e) => console.error(e));
    return () => {
      gone = true;
      unlisten?.();
    };
  });

  onMount(async () => {
    const info = await api.appInfo().catch(() => null);
    if (info?.catalogTooNew) tooNew = info.catalogTooNew;
    else {
      lib.init();
      void migrateLocalDocs().then(() => Promise.all([album.loadProjects(), slideshow.loadProjects()]));
    }
  });

  // Tastenkürzel wie in gängigen Fotoverwaltungen
  /** F11: echtes Vollbild (ohne Titelleiste und Taskleiste) ein/aus. Das
   *  Fenster startet maximiert. */
  async function toggleFullscreen() {
    try {
      if (isTauri) {
        const w = getCurrentWindow();
        await w.setFullscreen(!(await w.isFullscreen()));
      } else if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch {
      // Vollbild wird nicht überall erlaubt
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (keymap.is(e, "fullscreen")) {
      e.preventDefault();
      toggleFullscreen();
      return;
    }
    if (isTyping(e) || lib.contextMenu || exportIds || renameIds || deleteImages || deleteOriginals || lib.merge || lib.importOpen) return;
    // Personen-, Album- und Diashow-Ansicht: Kein Foto ist zu sehen – Bewerten oder
    // Ablehnen träfe unbemerkt das zuletzt gewählte
    const noPhoto = lib.mode === "library" && (lib.view === "people" || lib.view === "album" || lib.view === "slideshow" || lib.view === "stats");
    // Befehl, Wirkung, nur mit sichtbarem Foto (Belegung: Einstellungen → Tastenkürzel)
    const actions: [string, () => void, boolean?][] = [
      ["import", () => (lib.importOpen = true)],
      ["export", openExport],
      ["rename", openRename],
      ["deleteRejected", openDeleteRejected],
      ["copySettings", () => lib.focused && dev.copyBasic(lib.focused.id)],
      ["pasteSettings", () => dev.pasteBasic(lib.pasteTargets())],
      ["hdr", () => lib.openMerge("hdr")],
      ["pano", () => lib.openMerge("pano")],
      ["focus", () => lib.openMerge("focus")],
      ["rejectNext", () => lib.rejectAndAdvance(), true],
      ...[0, 1, 2, 3, 4, 5].map((n) => [`rate${n}`, () => lib.rate(n), true] as [string, () => void, boolean]),
      ["pick", () => lib.flag(1), true],
      ["reject", () => lib.flag(-1), true],
      ["unflag", () => lib.flag(0), true],
      ["info", () => (infoOpen = !infoOpen)],
      [
        "grid",
        () => {
          lib.mode = "library";
          lib.view = "grid";
        },
      ],
      ["large", () => lib.focused && lib.openLarge(), true],
      // Vergleich auch aus dem Entwickeln (Auswahl im Filmstreifen)
      ["compare", () => lib.compare(), true],
      ["develop", () => lib.enterDevelop(), true],
      ["map", () => lib.openMap()],
    ];
    for (const [id, run, needsPhoto] of actions) {
      if (!keymap.is(e, id)) continue;
      if (needsPhoto && noPhoto) return;
      e.preventDefault();
      run();
      return;
    }
  }
</script>

<svelte:window {onkeydown} bind:innerWidth={winW} />

<div class="app" class:info={panelShown} style:--sidebar="{widths.sidebar}px" style:--info="{widths.panel}px">
  <div class="sidebar" class:open={sidebarOpen}>
    <Sidebar />
    <Splitter
      edge="right"
      value={widths.sidebar}
      min={SIDEBAR.min}
      max={widths.sidebarMax}
      def={SIDEBAR.def}
      label={t("Breite der Seitenleiste")}
      onchange={(v) => (prefs.sidebarWidth = v)}
      oncommit={() => prefs.save()}
    />
  </div>
  {#if sidebarOpen}
    <button class="scrim" aria-label={t("Seitenleiste schließen")} onclick={() => (sidebarOpen = false)}></button>
  {/if}

  <main>
    <Toolbar
      ontogglesidebar={() => (sidebarOpen = !sidebarOpen)}
      ontoggleinfo={() => (infoOpen = !infoOpen)}
      ondeleterejected={openDeleteRejected}
      ondeleteoriginals={openDeleteOriginals}
    />
    {#if lib.mode === "develop" && lib.focused}
      <DevelopView />
    {:else if lib.view === "people" && lib.mode === "library"}
      <PeopleView />
    {:else if lib.view === "map" && lib.mode === "library" && lib.mapEnabled}
      <!-- Karte (mit Leaflet) erst beim Öffnen laden -->
      {#await import("./components/MapView.svelte") then m}
        <m.default />
      {/await}
    {:else if lib.view === "album" && lib.mode === "library" && album.state}
      <AlbumView />
    {:else if lib.view === "slideshow" && lib.mode === "library" && slideshow.state}
      <SlideshowView />
    {:else if lib.view === "stats" && lib.mode === "library"}
      <StatsView />
    {:else if lib.view === "compare" && lib.compareItems.length >= 2}
      <Compare />
    {:else if lib.view === "loupe" && lib.focused}
      <Loupe />
    {:else}
      <Grid />
    {/if}
  </main>

  {#snippet panelSplitter()}
    <Splitter
      edge="left"
      value={widths.panel}
      min={developing ? DEVELOP.min : INFO.min}
      max={widths.panelMax}
      def={developing ? DEVELOP.def : INFO.def}
      label={developing ? t("Breite der Bearbeitungsleiste") : t("Breite der Infoleiste")}
      onchange={setPanel}
      oncommit={() => prefs.save()}
    />
  {/snippet}
  {#if developing && lib.focused}
    <div class="info-panel"><DevelopPanel onexport={openExport} />{@render panelSplitter()}</div>
  {:else if infoOpen && lib.view !== "album" && lib.view !== "slideshow" && lib.view !== "stats"}
    <div class="info-panel"><InfoPanel onexport={openExport} />{@render panelSplitter()}</div>
  {/if}
</div>

{#if exportIds}
  <ExportDialog ids={exportIds} onclose={() => (exportIds = null)} />
{/if}

{#if renameIds}
  <RenameDialog ids={renameIds} onclose={() => (renameIds = null)} />
{/if}

{#if lib.contextMenu}
  <ContextMenu x={lib.contextMenu.x} y={lib.contextMenu.y} onclose={() => (lib.contextMenu = null)} onrename={openRename} />
{/if}

{#if album.dialog}
  <AlbumDialog scope={album.dialog.scope} title={album.dialog.title} onclose={() => (album.dialog = null)} />
{/if}

{#if slideshow.dialog}
  <SlideshowDialog scope={slideshow.dialog.scope} title={slideshow.dialog.title} onclose={() => (slideshow.dialog = null)} />
{/if}

{#if slideshow.playing && slideshow.state}
  <SlideshowPlayer from={slideshow.playing.from} />
{/if}

{#if lib.cull}
  <CullDialog scope={lib.cull.scope} title={lib.cull.title} onclose={() => (lib.cull = null)} />
{/if}

{#if superres.dialog}
  <SuperresDialog ids={superres.dialog} onclose={() => (superres.dialog = null)} />
{/if}

{#if archive.dialog}
  <ArchiveDialog path={archive.dialog.path} name={archive.dialog.name} onclose={() => (archive.dialog = null)} />
{/if}

{#if lib.merge}
  <MergeDialog kind={lib.merge.kind} ids={lib.merge.ids} onclose={() => (lib.merge = null)} />
{/if}

{#if lib.importOpen}
  <ImportDialog onclose={() => (lib.importOpen = false)} />
{/if}

{#if dev.presetDialog}
  <PresetDialog />
{/if}

{#if tooNew}
  <CatalogTooNew message={tooNew} />
{:else}
  <UpdateDialog />
  <GpuPromptDialog />
{/if}

{#if deleteImages}
  <DeleteRejectedDialog images={deleteImages} onclose={() => (deleteImages = null)} />
{/if}
{#if deleteOriginals}
  <DeleteRejectedDialog images={deleteOriginals} originals onclose={() => (deleteOriginals = null)} />
{/if}

{#if dev.exportProgress && !dev.exportProgress.finished}
  <div class="toast" role="status">
    {t("Exportiere {done} von {total}", { done: dev.exportProgress.done + 1, total: dev.exportProgress.total })}{dev.exportProgress.current ? `: ${dev.exportProgress.current}` : ""}
  </div>
{:else if originals.progress && !originals.progress.finished}
  <div class="toast" role="status">
    {t("Übernehme ins Original {done} von {total}", { done: originals.progress.done + 1, total: originals.progress.total })}{originals.progress.current ? `: ${originals.progress.current}` : ""}
  </div>
{:else if superres.progress && !superres.progress.finished}
  {@const sp = superres.progress}
  <div class="toast archive" role="status">
    <span>
      {t("Super-Auflösung {done} von {total}", { done: sp.done + 1, total: sp.total })}{sp.current ? `: ${sp.current}` : ""}{sp.tilesTotal ? ` · ${Math.round((100 * sp.tilesDone) / sp.tilesTotal)} %` : ""}
    </span>
    <button class="btn quiet" onclick={() => superres.cancel()}>{t("Abbrechen")}</button>
  </div>
{:else if archive.progress && !archive.progress.finished}
  <div class="toast archive" role="status">
    <span>
      {archive.progress.checking
        ? t("Prüfe doppelte Dateien {done} von {total}", { done: Math.min(archive.progress.done + 1, archive.progress.total), total: archive.progress.total })
        : t("Archiviere {done} von {total}", { done: archive.progress.done + 1, total: archive.progress.total })}{archive.progress.current ? `: ${archive.progress.current}` : ""}
    </span>
    <button class="btn quiet" onclick={() => archive.cancel()}>{t("Abbrechen")}</button>
  </div>
{:else if lib.importRunning && lib.importProgress && !lib.importOpen}
  <div class="toast" role="status">
    {t("Import: {done} von {total}", { done: lib.importProgress.done, total: lib.importProgress.total })}{lib.importProgress.current ? ` · ${lib.importProgress.current}` : ""}
  </div>
{:else if lib.mergeProgress && !lib.mergeProgress.finished && !lib.merge}
  <div class="toast" role="status">
    {t("Zusammenfügen: {stage}", { stage: lib.mergeProgress.stage })}{lib.mergeProgress.total > 1
      ? ` (${t("{done} von {total}", { done: lib.mergeProgress.done, total: lib.mergeProgress.total })})`
      : " …"}
  </div>
{/if}

{#if lib.message}
  <div
    class="toast message"
    class:error={lib.message.kind === "error"}
    class:stacked={Boolean(
      (dev.exportProgress && !dev.exportProgress.finished) ||
      (originals.progress && !originals.progress.finished) ||
      (superres.progress && !superres.progress.finished) ||
      (archive.progress && !archive.progress.finished) ||
      (lib.importRunning && lib.importProgress && !lib.importOpen) ||
      (lib.mergeProgress && !lib.mergeProgress.finished && !lib.merge)
    )}
    role={lib.message.kind === "error" ? "alert" : "status"}
  >
    <span>{lib.message.text}</span>
    <button class="btn quiet" aria-label={t("Schließen")} onclick={() => (lib.message = null)}>×</button>
  </div>
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: var(--sidebar) minmax(0, 1fr);
    height: 100%;
  }
  .app.info {
    grid-template-columns: var(--sidebar) minmax(0, 1fr) var(--info);
  }
  .sidebar,
  .info-panel {
    position: relative;
    min-height: 0;
  }
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .scrim {
    display: none;
  }
  .toast {
    position: fixed;
    left: 50%;
    bottom: 20px;
    transform: translateX(-50%);
    z-index: 70;
    max-width: min(560px, calc(100vw - 32px));
    padding: 9px 14px;
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    box-shadow: 0 10px 28px rgb(0 0 0 / 0.4);
  }
  .toast.error {
    border-color: var(--reject);
  }
  .toast.message {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .toast.message.stacked {
    bottom: 68px;
  }
  .toast.archive {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .toast.archive span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (max-width: 800px) {
    .app,
    .app.info {
      grid-template-columns: minmax(0, 1fr);
    }
    .sidebar {
      position: fixed;
      inset: 0 auto 0 0;
      width: min(var(--sidebar), 85vw);
      z-index: 30;
      transform: translateX(-100%);
      transition: transform 0.18s ease-out;
    }
    .sidebar.open {
      transform: none;
    }
    .scrim {
      display: block;
      position: fixed;
      inset: 0;
      z-index: 20;
      background: rgb(0 0 0 / 0.5);
    }
    .info-panel {
      position: fixed;
      inset: auto 0 0 0;
      max-height: 55vh;
      z-index: 15;
      border-top: 1px solid var(--line);
    }
  }
</style>
