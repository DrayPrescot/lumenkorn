<script lang="ts">
  // KI und Grafikkarte im Einstellungsmenü (SettingsDialog): `part` wählt den
  // Abschnitt.
  import { api, type AccelPreference, type AiComponent, type Benchmark } from "../lib/api";
  import { gpuLabel } from "../lib/gpuPrompt";
  import { lib } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";
  import { onMount } from "svelte";
  import { t, num } from "../lib/i18n";

  let { part }: { part: "ai" | "gpu" } = $props();

  const s = $derived(lib.ai);
  // Status beim Öffnen frisch holen (Modelle können inzwischen geladen sein)
  onMount(() => {
    void lib.refreshAi();
    void lib.refreshPeople();
  });

  const d = $derived(lib.aiDownload?.progress);
  const mb = (b: number) => `${num(Math.round(b / 1_000_000))} MB`;
  const pct = $derived(d && d.total ? Math.min(100, (d.done / d.total) * 100) : null);

  const ps = $derived(lib.peopleStatus);
  /** Schalter: Scheitert das Speichern, zeigt er wieder den wirklichen Stand. */
  async function toggle(e: Event, key: "faces" | "autoTag" | "developGpu") {
    const input = e.currentTarget as HTMLInputElement;
    const on = input.checked;
    if (!(await lib.setAiSettings({ [key]: on }))) input.checked = !on;
  }

  async function toggleFaces(e: Event) {
    await toggle(e, "faces");
    await lib.refreshPeople();
  }

  // Downloads laufen nacheinander; ein Klick während eines Downloads reiht ein
  async function download(component: AiComponent = "clip") {
    try {
      await api.aiDownload(component);
      await lib.refreshAi();
    } catch (e) {
      lib.notify(String(e), "error");
    }
  }

  /** Beschriftung eines Download-Knopfs: lädt gerade, wartet oder `label` */
  const dlLabel = (c: AiComponent, label: string) =>
    lib.aiDownload?.component === c ? t("Wird geladen …") : lib.aiPending(c) ? t("Wartet …") : label;

  // Was noch fehlt – für „Alle herunterladen“ bei einer neuen Installation
  const missing = $derived.by(() => {
    if (!s) return [] as AiComponent[];
    const m: AiComponent[] = [];
    if (!s.modelReady || !s.runtimePath) m.push("clip");
    if (!(s.masksReady && s.skyReady && s.partsReady && s.samReady)) m.push("masks");
    if (!s.denoiseReady) m.push("denoise");
    if (!s.upscaleReady) m.push("upscale");
    if (ps && !ps.ready) m.push("faces");
    if (!s.repairReady) m.push("repair");
    if (!s.animalsReady) m.push("animals");
    if (!s.relightReady) m.push("relight");
    return m;
  });
  const missingIdle = $derived(missing.filter((c) => !lib.aiPending(c)));
  async function downloadAll() {
    for (const c of missingIdle) await download(c);
  }

  const toggleAuto = (e: Event) => toggle(e, "autoTag");

  // --- Grafikkarte ---------------------------------------------------------
  const gb = (b: number) => `${Math.round(b / 2 ** 30)} GB`;
  const gpuInstalled = $derived(s?.gpuRuntimes.filter((g) => g.installed) ?? []);
  const gpuMissing = $derived(s?.gpuRuntimes.filter((g) => !g.installed) ?? []);
  const device = $derived(s?.accel.devices[0]);
  const dev = $derived(s?.accel.develop);
  // Name aus dem Betriebssystem (mit Speicher) bevorzugt, sonst vom Grafiktreiber
  const deviceLabel = $derived(
    device
      ? `${gpuLabel(device)}${device.memory ? ` · ${t("{size} Grafikspeicher", { size: gb(device.memory) })}` : ""}`
      : dev?.info && dev.info.kind !== "software"
        ? dev.info.name
        : null,
  );
  const devText = $derived.by(() => {
    if (!dev) return "";
    if (!dev.enabled) return t("Regler, Masken und Export rechnet der Prozessor.");
    if (dev.available === null) return t("Grafikkarte wird gesucht …");
    if (!dev.available) return t("Nicht verfügbar – es rechnet der Prozessor ({error}).", { error: dev.error ?? t("unbekannt") });
    const base = t("Aktiv: {name} über {backend}.", { name: String(dev.info?.name), backend: String(dev.info?.backend) });
    return dev.error ? `${base} ${t("Letzter Fehler, dabei auf den Prozessor ausgewichen: {error}", { error: dev.error })}` : base;
  });

  async function toggleDevelopGpu(e: Event) {
    await toggle(e, "developGpu");
    // Erkennung läuft im Hintergrund – kurz danach erneut nachsehen
    setTimeout(() => void lib.refreshAi(), 1500);
  }
  const MODEL_LABELS: Record<string, string> = {
    "drunet.onnx": t("Rauschreduzierung"),
    "subject.onnx": t("Motiv"),
    "sam2-encoder.onnx": t("Objekt per Klick"),
    "owlv2-ensemble.onnx": t("Personen und Tiere"),
    "vision.onnx": t("Schlagworte"),
    "bioclip2-vision-fp16.onnx": t("Tierarten"),
  };
  const placements = $derived(
    (s?.accel.active.placements ?? []).filter((p) => MODEL_LABELS[p.model]).map((p) => ({ ...p, label: MODEL_LABELS[p.model] })),
  );
  const activeLabel = $derived.by(() => {
    const lib_ = s?.accel.active.library;
    if (!lib_) return null;
    if (lib_ === "cpu" || !s?.accel.active.gpuEnabled) return t("Prozessor (CPU)");
    return s?.gpuRuntimes.find((g) => g.backend === lib_)?.label ?? lib_;
  });

  let bench = $state<Benchmark | null>(null);
  let benchRunning = $state(false);

  async function setAccel(e: Event) {
    if (!s) return;
    bench = null;
    const select = e.currentTarget as HTMLSelectElement;
    const before = s.settings.accel;
    if (!(await lib.setAiSettings({ accel: select.value as AccelPreference }))) select.value = before;
  }

  async function benchmark() {
    benchRunning = true;
    bench = null;
    try {
      bench = await api.aiBenchmark();
    } catch (e) {
      lib.notify(String(e), "error");
    } finally {
      benchRunning = false;
      await lib.refreshAi();
    }
  }

  const secs = (v: number) =>
    v < 1 ? `${num(v, { maximumFractionDigits: 2 })} s`
    : v < 90 ? `${Math.round(v)} s`
    : `${Math.round(v / 60)} min`;

  async function retag() {
    try {
      await api.aiRetagAll();
      await lib.refreshAi();
      lib.notify(t("Alle Fotos werden neu analysiert."));
    } catch (e) {
      lib.notify(String(e), "error");
    }
  }

  async function rescanFaces() {
    try {
      await api.peopleRescan();
      await lib.refreshPeople();
      lib.notify(t("Alle Fotos werden erneut nach Gesichtern durchsucht. Namen bleiben erhalten."));
    } catch (e) {
      lib.notify(String(e), "error");
    }
  }
</script>

<div class="panel">
  {#if part === "ai"}
    <p class="lead">
      {t("Lumenkorn erkennt Motive, Orte, Licht und Wetter und vergibt passende Schlagworte. Außerdem kannst du nach Bildinhalten suchen, etwa „Hund am Strand“. Alles läuft auf diesem Gerät, kein Foto verlässt den Rechner.")}
    </p>

    {#if s?.crashNotice}
      <div class="box crash">
        {#each s.crashNotice.split("\n\n") as para, i (i)}
          <p>{para}</p>
        {/each}
        <button
          class="btn"
          onclick={async () => {
            try {
              await api.aiDismissNotice();
              await lib.refreshAi();
            } catch (e) {
              lib.notify(String(e), "error");
            }
          }}>{t("Verstanden")}</button
        >
      </div>
    {/if}

    {#if s}
      <div class="sub">
        <label class="check master">
          <input type="checkbox" checked={s.settings.enabled} onchange={(e) => lib.setAiEnabled(e.currentTarget.checked)} />
          {t("KI-Funktionen verwenden")}
        </label>
        <p class="muted small">
          {s.settings.enabled
            ? t("Auf schwachen Rechnern ausschalten: Dann lädt Lumenkorn keine KI-Modelle, analysiert nichts im Hintergrund und braucht deutlich weniger Arbeitsspeicher.")
            : t("Ausgeschaltet: keine KI-Modelle, keine Analyse im Hintergrund, keine Suche nach Bildinhalten. Vorhandene Schlagworte, Personen, Masken, Entrauschungen und Reparaturen bleiben erhalten und wirken weiter.")}
        </p>
      </div>
    {/if}

    {#if s && !s.settings.enabled}
      <!-- Ausgeschaltet: nichts zum Herunterladen oder Einstellen anbieten -->
    {:else}
    {#if lib.aiDownload}
      <div class="progress">
        <div class="line">
          <span>{d ? t("{item} ({index} von {count})", { item: d.item, index: d.index, count: d.count }) : t("Verbinde …")}</span>
          <span class="muted">{d ? `${mb(d.done)}${d.total ? t(" von {size}", { size: mb(d.total) }) : ""}` : ""}</span>
        </div>
        <progress max="100" value={pct ?? undefined}></progress>
        <div class="actions">
          <button class="btn quiet" onclick={() => api.aiCancelDownload().catch((e) => lib.notify(String(e), "error"))}>{t("Abbrechen")}</button>
          {#if lib.aiDownload.queued.length}
            <span class="muted small">{t("Danach noch {n} weitere", { n: lib.aiDownload.queued.length })}</span>
          {/if}
        </div>
      </div>
    {/if}

    {#if missing.length > 1 && missingIdle.length}
      <div class="actions">
        <button class="btn" onclick={downloadAll}>{t("Alle KI-Komponenten herunterladen")}</button>
      </div>
    {/if}

    {#if s}
      <div class="sep"></div>
      <h4>{t("Modellqualität")}</h4>
      <div class="box">
        <label class="check">
          <input
            type="radio"
            name="ai-quality"
            value="standard"
            checked={(s.settings.quality ?? "standard") === "standard"}
            onchange={() => void lib.setAiSettings({ quality: "standard" })}
          />
          {t("Standard (CLIP, IS-Net, SFace) – schnell und sparsam")}
        </label>
        <label class="check">
          <input
            type="radio"
            name="ai-quality"
            value="pro"
            checked={s.settings.quality === "pro"}
            onchange={() => void lib.setAiSettings({ quality: "pro" })}
          />
          {t("Pro (SigLIP 2, BiRefNet Lite, AuraFace-v1) – bessere Suche auf Deutsch, schärfere Kanten & genauere Gesichter")}
        </label>
        <p class="muted small">
          {t("SigLIP 2 (Apache 2.0, 768-dim) verbessert die deutschsprachige Verschlagwortung & Suche deutlich. BiRefNet Lite (MIT) liefert feinere Motivkanten bei Haaren/Fell. AuraFace-v1 (Apache 2.0) nutzt 512-dim-Embeddings.")}
        </p>
        {#if !s.clipProReady || !s.masksProReady || !s.facesProReady}
          <div class="actions">
            {#if !s.clipProReady}
              <button class="btn small" disabled={lib.aiPending("clipPro")} onclick={() => download("clipPro")}>
                {dlLabel("clipPro", t("SigLIP 2 laden ({size})", { size: mb(s.clipProDownloadSize) }))}
              </button>
            {/if}
            {#if !s.masksProReady}
              <button class="btn small" disabled={lib.aiPending("masksPro")} onclick={() => download("masksPro")}>
                {dlLabel("masksPro", t("BiRefNet Lite laden ({size})", { size: mb(s.masksProDownloadSize) }))}
              </button>
            {/if}
            {#if !s.facesProReady}
              <button class="btn small" disabled={lib.aiPending("facesPro")} onclick={() => download("facesPro").then(() => lib.refreshPeople())}>
                {dlLabel("facesPro", t("AuraFace-v1 laden ({size})", { size: mb(s.facesProDownloadSize) }))}
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    <h4>{t("Motiverkennung")}</h4>
    {#if !s}
      <p class="muted">{t("Status wird geladen …")}</p>
    {:else if !s.modelReady || !s.runtimePath}
      <div class="box">
        <p>
          {t("Benötigt einmalig etwa")} <strong>{mb(s.downloadSize)}</strong>{t(": die ONNX-Laufzeit (von GitHub) und das Bildmodell CLIP ViT-B/32 (von Hugging Face).")}
        </p>
        {#if !s.runtimeDownloadable && !s.runtimePath}
          <p class="warn">
            {t("Für diese Plattform gibt es keinen automatischen Download der Laufzeit. Lege die ONNX-Runtime-Bibliothek unter")}
            <code>{s.modelDir.replace(/clip-vit-b32$/, "runtime")}</code>{t(" ab.")}
          </p>
        {/if}
        <button class="btn primary" disabled={lib.aiPending("clip")} onclick={() => download("clip")}>{dlLabel("clip", t("KI-Komponenten herunterladen"))}</button>
      </div>
    {:else}
      <dl>
        <dt>{t("Analysiert")}</dt>
        <dd>
          {t("{done} von {total} Fotos", { done: s.analyzed, total: s.total })}
          {#if s.total}<progress max={s.total} value={s.analyzed}></progress>{/if}
        </dd>
      </dl>
      {#if s.error}
        <p class="warn">{t("Das Modell konnte nicht geladen werden: {error}", { error: s.error })}</p>
      {/if}
      <label class="check">
        <input type="checkbox" checked={s.settings.autoTag} onchange={toggleAuto} />
        {t("Neue Fotos automatisch verschlagworten")}
      </label>
      <div class="actions">
        <button class="btn" onclick={retag}>{t("Alle neu analysieren")}</button>
      </div>
    {/if}

    {#if s}
      <div class="sep"></div>
      <h4>{t("Tiererkennung")}</h4>
      {#if s.animalsReady}
        <p class="muted">{t("Installiert: Fotos mit Tieren bekommen die Art als Schlagwort (z. B. Vogel → Meise → Blaumeise). Schon analysierte Fotos werden im Hintergrund nachbestimmt.")}</p>
        <div class="box">
          <strong>{t("BioCLIP-Wörterbuch")}</strong>
          <label class="check">
            <input
              type="radio"
              name="bioclip-tier"
              value={1}
              checked={(s.settings.bioclipTier ?? 1) === 1}
              onchange={() => void lib.setAiSettings({ bioclipTier: 1 })}
            />
            {t("Stufe 1: Standard (wie bisher)")}
          </label>
          <label class="check">
            <input
              type="radio"
              name="bioclip-tier"
              value={2}
              checked={s.settings.bioclipTier === 2}
              onchange={() => void lib.setAiSettings({ bioclipTier: 2 })}
            />
            {t("Stufe 2: Erweitert (mehr Arten weltweit)")}
          </label>
          <label class="check">
            <input
              type="radio"
              name="bioclip-tier"
              value={3}
              checked={s.settings.bioclipTier === 3}
              onchange={() => void lib.setAiSettings({ bioclipTier: 3 })}
            />
            {t("Stufe 3: Vollständig (maximale Artenliste)")}
          </label>
          {#if !s.animalsTier2Ready || !s.animalsTier3Ready}
            <div class="actions">
              {#if !s.animalsTier2Ready}
                <button class="btn small" disabled={lib.aiPending("animalsTier2")} onclick={() => download("animalsTier2")}>
                  {dlLabel("animalsTier2", t("Stufe 2 von GitHub laden ({size})", { size: mb(s.animalsTier2DownloadSize) }))}
                </button>
              {/if}
              {#if !s.animalsTier3Ready}
                <button class="btn small" disabled={lib.aiPending("animalsTier3")} onclick={() => download("animalsTier3")}>
                  {dlLabel("animalsTier3", t("Stufe 3 von GitHub laden ({size})", { size: mb(s.animalsTier3DownloadSize) }))}
                </button>
              {/if}
            </div>
          {/if}
        </div>
        {#if s.animalsProgress}
          <dl>
            <dt>{t("Analysiert")}</dt>
            <dd>
              {t("{done} von {total} Fotos", { done: s.animalsProgress.done, total: s.animalsProgress.total })}
              {#if s.animalsProgress.total}<progress max={s.animalsProgress.total} value={s.animalsProgress.done}></progress>{/if}
            </dd>
          </dl>
          {#if !s.settings.autoTag && s.animalsProgress.done < s.animalsProgress.total}
            <p class="muted small">{t("Pausiert, solange „Neue Fotos automatisch verschlagworten“ ausgeschaltet ist.")}</p>
          {/if}
        {/if}
      {:else}
        <div class="box">
          <p>
            {t("Ohne Zusatz bestimmt die Verschlagwortung Tierarten mit dem allgemeinen Modell – bei kleinen Vögeln oder Insekten oft nur grob („Vogel“). BioCLIP 2 ist auf Tiere und Pflanzen spezialisiert und erkennt die Art auch, wenn das Tier klein im Bild ist. Lumenkorn lädt dafür etwa")}
            <strong>{mb(s.animalsDownloadSize)}</strong>{t(" (MIT-Lizenz) von Hugging Face. Es rechnet nur bei Fotos, auf denen ein Tier zu sehen ist.")}
          </p>
          <button class="btn primary" disabled={lib.aiPending("animals")} onclick={() => download("animals")}>{dlLabel("animals", t("BioCLIP 2 herunterladen"))}</button>
        </div>
      {/if}
    {/if}

    {#if s && ps}
      <div class="sep"></div>
      <h4>{t("Personenerkennung")}</h4>
      {#if ps.ready}
        <dl>
          <dt>{t("Analysiert")}</dt>
          <dd>
            {t("{done} von {total} Fotos, {faces} Gesichter", { done: ps.analyzed, total: ps.total, faces: ps.faces })}
            {#if ps.total}<progress max={ps.total} value={ps.analyzed}></progress>{/if}
          </dd>
        </dl>
        {#if ps.error}<p class="warn">{t("Modelle konnten nicht geladen werden: {error}", { error: ps.error })}</p>{/if}
        <label class="check">
          <input type="checkbox" checked={s.settings.faces} onchange={toggleFaces} />
          {t("Gesichter in neuen Fotos suchen")}
        </label>
        <div class="actions">
          <button class="btn" onclick={rescanFaces}>
            {t("Alle neu durchsuchen")}
          </button>
        </div>
      {:else}
        <div class="box">
          <p>
            {t("Findet Gesichter (YuNet) und gruppiert gleiche Personen (SFace), damit du sie benennen und danach filtern kannst. Einmalig etwa")}
            <strong>{mb(ps.downloadSize)}</strong> {t("aus dem OpenCV Model Zoo (MIT bzw. Apache-2.0). Gesichtsdaten bleiben auf diesem Rechner.")}
          </p>
          <button class="btn primary" disabled={lib.aiPending("faces")} onclick={() => download("faces").then(() => lib.refreshPeople())}>{dlLabel("faces", t("Personenerkennung herunterladen"))}</button>
        </div>
      {/if}
    {/if}

    {#if s}
      <div class="sep"></div>
      <h4>{t("KI-Rauschreduzierung")}</h4>
      {#if s.denoiseReady}
        <p class="muted">{t("Installiert: im Entwickeln-Modus unter „Details“.")}</p>
      {:else}
        <div class="box">
          <p>
            {t("DRUNet entfernt Bildrauschen, ohne Details zu verwischen. Lumenkorn lädt die Original-Gewichte (etwa")}
            <strong>{mb(s.denoiseDownloadSize)}</strong>{t(", MIT-Lizenz) von GitHub und bereitet das Modell lokal vor.")}
          </p>
          <button class="btn primary" disabled={lib.aiPending("denoise")} onclick={() => download("denoise")}>{dlLabel("denoise", t("Rauschreduzierung herunterladen"))}</button>
        </div>
      {/if}
    {/if}

    {#if s}
      <div class="sep"></div>
      <h4>{t("Super-Auflösung")}</h4>
      {#if s.upscaleReady}
        <p class="muted">{t("Installiert: im Kontextmenü eines Fotos unter „Super-Auflösung …“.")}</p>
      {:else}
        <div class="box">
          <p>
            {t("Vergrößert Fotos auf doppelte Breite und Höhe, als neue DNG-Datei neben dem Original. Lumenkorn lädt die Gewichte von 2xNomosUni Compact (Philip Hofmann, CC BY 4.0, etwa")}
            <strong>{mb(s.upscaleDownloadSize)}</strong>{t(") von Hugging Face und bereitet das Modell lokal vor.")}
          </p>
          <button class="btn primary" disabled={lib.aiPending("upscale")} onclick={() => download("upscale")}>{dlLabel("upscale", t("Super-Auflösung herunterladen"))}</button>
        </div>
      {/if}
    {/if}

    {#if s}
      <div class="sep"></div>
      <h4>{t("Neubelichtung")}</h4>
      {#if s.relightReady}
        <p class="muted">{t("Installiert: im Entwickeln-Modus unter „Licht“.")}</p>
      {:else}
        <div class="box">
          <p>
            {t("Schätzt Tiefe und Ausrichtung der Flächen im Foto, damit neue Lampen Gesichter und Dinge plastisch beleuchten. Lumenkorn lädt MoGe-2 (Microsoft Research, MIT-Lizenz, etwa")}
            <strong>{mb(s.relightDownloadSize)}</strong>{t(") von Hugging Face.")}
          </p>
          <button class="btn primary" disabled={lib.aiPending("relight")} onclick={() => download("relight")}>{dlLabel("relight", t("Neubelichtung herunterladen"))}</button>
        </div>
      {/if}
    {/if}

    {#if s}
      <div class="sep"></div>
      <h4>{t("KI-Masken")}</h4>
      {#if s.masksReady && s.skyReady && s.partsReady && s.samReady}
        <p class="muted">{t("Installiert: „Motiv“, „Objekt per Klick“, KI-„Himmel“, „Person“ und „Tier“ im Entwickeln-Modus unter „Masken“.")}</p>
      {:else}
        <div class="box">
          <p>
            {t("„Motiv auswählen“ (IS-Net), „Objekt per Klick“ (Segment Anything), die KI-Himmelserkennung (skyseg) sowie Personen und Tiere (OWLv2, MediaPipe) benötigen einmalig etwa")}
            <strong>{mb(s.masksDownloadSize)}</strong> {t("von GitHub und Hugging Face. „Himmel“ funktioniert auch ohne, wird damit aber deutlich genauer.")}
          </p>
          <button class="btn primary" disabled={lib.aiPending("masks")} onclick={() => download("masks")}>{dlLabel("masks", t("KI-Masken herunterladen"))}</button>
        </div>
      {/if}
    {/if}

    <p class="note">
      {t("KI-Schlagworte sind gestrichelt umrandet und lassen sich wie eigene entfernen. Eigene Schlagworte werden nie überschrieben.")}
    </p>
    {/if}
  {:else}
    {#if !s}
      <p class="muted">{t("Wird geladen …")}</p>
    {:else}
      {#if deviceLabel}
        <p class="muted">{t("Erkannt: {device}", { device: deviceLabel })}</p>
      {/if}
      <div class="sub">
        <label class="check">
          <input type="checkbox" checked={s.settings.developGpu} onchange={toggleDevelopGpu} />
          {t("Bildbearbeitung auf der Grafikkarte")}
        </label>
        <p class="muted small" class:warn={dev?.enabled && (dev.available === false || dev.error)}>{devText}</p>
      </div>
      <h5>{t("KI-Modelle")}</h5>
      {#if !s.settings.enabled}
        <p class="muted">{t("Die KI ist ausgeschaltet (Einstellungen → KI).")}</p>
      {:else if s.gpuRuntimes.length === 0}
        <p class="muted">{t("Auf dieser Plattform rechnet die KI auf dem Prozessor.")}</p>
      {:else if gpuInstalled.length === 0}
        <div class="box">
          <p>
            {t("Die KI braucht dafür eine GPU-fähige ONNX Runtime. Damit laufen Rauschreduzierung und Motiv-Erkennung um ein Vielfaches schneller. Funktioniert mit AMD-, NVIDIA- und Intel-Grafik über den normalen Treiber")}{s.gpuRuntimes[0].backend === "webgpu"
              ? t(" (Vulkan – unter Linux genügt Mesa, ROCm ist nicht nötig)")
              : " (DirectX 12)"}{t(". Einmalig etwa")} <strong>{mb(s.gpuRuntimes[0].downloadSize)}</strong>.
          </p>
          <div class="actions">
            <button class="btn primary" disabled={lib.aiPending(s.gpuRuntimes[0].backend)} onclick={() => download(s.gpuRuntimes[0].backend)}>
              {dlLabel(s.gpuRuntimes[0].backend, t("GPU-Unterstützung herunterladen"))}
            </button>
            {#each s.gpuRuntimes.slice(1) as alt (alt.backend)}
              <button class="btn quiet" disabled={lib.aiPending(alt.backend)} onclick={() => download(alt.backend)}>{dlLabel(alt.backend, t("Alternative: {label}", { label: alt.label }))}</button>
            {/each}
          </div>
        </div>
      {:else}
        <dl>
          <dt>{t("Rechenwerk")}</dt>
          <dd>
            <select value={s.settings.accel} onchange={setAccel}>
              <option value="auto">{t("Automatisch (Grafikkarte)")}</option>
              {#if gpuInstalled.length > 1}
                {#each gpuInstalled as g (g.backend)}
                  <option value={g.backend}>{g.label}</option>
                {/each}
              {/if}
              <option value="cpu">{t("Nur Prozessor (CPU)")}</option>
            </select>
          </dd>
          <dt>{t("Aktiv")}</dt>
          <dd>{activeLabel ?? t("– (wird beim ersten Einsatz geladen)")}</dd>
          {#if placements.length}
            <dt>{t("Modelle")}</dt>
            <dd class="chips">
              {#each placements as p (p.model)}
                <span class="chip" class:gpu={p.gpu} title={p.gpu ? t("Rechnet auf der Grafikkarte") : t("Rechnet auf dem Prozessor – nicht alle Operationen dieses Modells laufen auf der Grafikkarte")}>
                  {p.label}: {p.gpu ? "GPU" : "CPU"}
                </span>
              {/each}
            </dd>
          {/if}
        </dl>
        {#if s.accel.restartRequired}
          <div class="box">
            <p>{t("Die GPU-Laufzeit ist installiert und wird nach einem Neustart von Lumenkorn geladen.")}</p>
            <button class="btn primary" onclick={() => api.appRestart()}>{t("Jetzt neu starten")}</button>
          </div>
        {/if}
        {#if s.accel.active.gpuError}
          <p class="warn">
            {t("Die Grafikkarte konnte nicht genutzt werden, die KI rechnet auf dem Prozessor: {error}", { error: s.accel.active.gpuError })}
          </p>
        {/if}
        {#if s.denoiseReady && !s.accel.restartRequired}
          <div class="actions bench">
            <button class="btn" onclick={benchmark} disabled={benchRunning}>
              {benchRunning ? t("Messe …") : t("Geschwindigkeit testen")}
            </button>
            {#if bench}
              <span>
                {bench.gpu ? `GPU (${bench.backend})` : "CPU"}: {t("{size}×{size} Pixel in {time} – Rauschreduzierung eines 24-MP-Fotos etwa {time24}", { size: String(bench.size), time: secs(bench.seconds), time24: secs(bench.seconds24mp) })}
              </span>
            {/if}
          </div>
        {/if}
        {#if gpuMissing.length}
          <div class="actions">
            {#each gpuMissing as alt (alt.backend)}
              <button class="btn quiet" disabled={lib.aiPending(alt.backend)} onclick={() => download(alt.backend)}>
                {dlLabel(alt.backend, t("Zusätzlich {label} laden ({size})", { label: alt.label, size: mb(alt.downloadSize) }))}
              </button>
            {/each}
          </div>
        {/if}
      {/if}
    {/if}

  {/if}
</div>

<style>
  .panel {
    display: grid;
    /* Spalte nie breiter als der Bereich: sonst schiebt ein langer Pfad ohne
       Leerzeichen (z. B. in der Absturzmeldung) alles seitlich heraus. */
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
  }
  p {
    margin: 0;
  }
  .lead {
    color: var(--muted);
    max-width: 60ch;
  }
  .box {
    display: grid;
    gap: 12px;
    padding: 12px;
    background: var(--raised);
    border-radius: var(--radius-m);
  }
  .box .btn {
    justify-self: start;
  }
  .progress {
    display: grid;
    gap: 8px;
  }
  .line {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  progress {
    width: 100%;
    height: 4px;
    appearance: none;
    border: 0;
    background: var(--line);
  }
  progress::-webkit-progress-bar {
    background: var(--line);
  }
  progress::-webkit-progress-value {
    background: var(--accent);
  }
  progress::-moz-progress-bar {
    background: var(--accent);
  }
  .progress .btn {
    justify-self: start;
  }
  dl {
    display: grid;
    grid-template-columns: 90px 1fr;
    gap: 8px 12px;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    display: grid;
    gap: 6px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .check input {
    accent-color: var(--accent);
  }
  .master {
    font-weight: 600;
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .warn {
    color: #e0a07f;
  }
  .sub {
    display: grid;
    gap: 4px;
  }
  .small {
    font-size: var(--step--1);
  }
  h5 {
    margin: 4px 0 0;
    font-size: var(--step--1);
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .crash {
    border: 1px solid #e0a07f;
  }
  .crash p {
    color: #e0a07f;
    /* Pfade wie C:\Users\…\lumenkorn.log dürfen überall umbrechen */
    overflow-wrap: anywhere;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--raised);
    color: var(--muted);
    font-size: var(--step--1);
  }
  .chip.gpu {
    color: var(--accent);
  }
  .bench {
    align-items: center;
    flex-wrap: wrap;
  }
  .bench span {
    color: var(--muted);
    font-size: var(--step--1);
  }
  select {
    justify-self: start;
  }
  .sep {
    border-top: 1px solid var(--line);
  }
  h4 {
    margin: 0;
    font-size: var(--step-0);
    font-weight: 600;
  }
  .note {
    color: var(--faint);
    font-size: var(--step--1);
  }
  code {
    font-size: var(--step--1);
    word-break: break-all;
  }
</style>
