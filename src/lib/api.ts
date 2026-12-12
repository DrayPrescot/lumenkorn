// Schnittstelle zum Rust-Kern. Läuft die Oberfläche ohne Tauri im Browser
// (`npm run dev`), springt ein Mock-Backend ein – praktisch fürs UI-Design.

import { invoke as tauriInvoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { t } from "./i18n";
import type { AlbumDoc, AlbumSuggestion, PhotoSource } from "./album";
import type {
  AiComponent,
  AiDownloadEvent,
  AiSettings,
  AiStatus,
  AnimalKind,
  AppInfo,
  AppSettings,
  ArchiveProgress,
  ArchiveQuality,
  ArchiveSummary,
  AutoTone,
  AutoWb,
  Backend,
  BakeProgress,
  BakeSummary,
  Benchmark,
  CullDecision,
  CullResult,
  CullStatus,
  DeleteOriginalsReport,
  DeleteReport,
  DevelopInfo,
  DevelopParams,
  DocKind,
  Edit,
  ExportConflicts,
  ExportOptions,
  ExportProgress,
  FaceInfo,
  FileTypeCount,
  FolderNode,
  ImageDetail,
  ImageMeta,
  ImageQuery,
  ImageSummary,
  ImageTag,
  ImportDone,
  ImportItem,
  ImportProgress,
  ImportSettings,
  LocationItem,
  MaskResult,
  MaskShape,
  MemoryStatus,
  MetaPatch,
  MetaReport,
  OriginalsReport,
  PeopleStatus,
  Person,
  PersonGroup,
  PersonPart,
  PhotoStats,
  PlaceHit,
  Preset,
  Project,
  PromptPoint,
  RejectedSummary,
  RelightMap,
  RenameItem,
  RenameOptions,
  RenameReport,
  RepairMethod,
  RetouchLevel,
  RetouchResult,
  Root,
  ScanProgress,
  ScanReport,
  Scope,
  ShiftEstimate,
  StyleStatus,
  SuperresPlan,
  SuperresProgress,
  TimeSuggestions,
  TransferGroups,
} from "./apiTypes";

export * from "./apiTypes";
export { pickFolder, pickMusicFiles, pickPdfTarget, pickVideoTarget } from "./dialogs";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type MockBackend = typeof import("./mock").mock;
let devMock: MockBackend | null = null;
let devMockLoad: Promise<MockBackend> | null = null;
/** Browser-Attrappe nur im Entwicklungsmodus nachladen (im Release-Bundle komplett entfernt). */
function loadMock(): Promise<MockBackend> {
  if (!import.meta.env.DEV) return Promise.reject(new Error("Nur in der App verfügbar"));
  if (devMock) return Promise.resolve(devMock);
  return (devMockLoad ??= import("./mock").then((m) => (devMock = m.mock)));
}


// --- Aufrufe ------------------------------------------------------------------

function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return isTauri ? tauriInvoke<T>(cmd, args) : loadMock().then((m) => m.invoke<T>(cmd, args));
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  openUrl: (url: string) => call<void>("open_url", { url }),
  appExit: () => call<void>("app_exit"),

  geoSearch: (query: string) => call<PlaceHit[]>("geo_search", { query }),
  geoSetLocation: (ids: number[], lat: number, lon: number, place: string | null = null) =>
    call<void>("geo_set_location", { ids, lat, lon, place }),
  geoClearLocation: (ids: number[]) => call<void>("geo_clear_location", { ids }),
  geoApply: (items: LocationItem[]) => call<void>("geo_apply", { items }),
  geoTimeSuggest: (query: ImageQuery, offsetS: number | null, windowS: number) =>
    call<TimeSuggestions>("geo_time_suggest", { query, offsetS, windowS }),
  setLanguage: (lang: "de" | "en") => call<void>("set_language", { lang }),

  listRoots: () => call<Root[]>("list_roots"),
  importDefaults: () => call<{ settings: ImportSettings; cards: string[] }>("import_defaults"),
  importScan: (source: string) => call<ImportItem[]>("import_scan", { source }),
  async importPreview(id: number): Promise<Blob> {
    if (!isTauri) return (await loadMock()).importPreview(id);
    const buf = await tauriInvoke<ArrayBuffer>("import_preview", { id });
    return new Blob([buf], { type: "image/jpeg" });
  },
  /** `shifts`: Abweichung der Uhr je Kamera (`""` ohne Kamera) in Sekunden */
  /** `source`: die eingelesene Quelle, deren Auswahl `ids` sind (das Backend prüft sie) */
  importStart: (source: string, ids: number[], target: string, event: string, deleteAfter: boolean, shifts: Record<string, number>) =>
    call<void>("import_start", { source, ids, target, event, deleteAfter, shifts }),
  importEstimateShift: (camera: string | null) => call<ShiftEstimate | null>("import_estimate_shift", { camera }),
  importCancel: () => call<void>("import_cancel"),
  importClose: () => call<void>("import_close"),
  addRoot: (path: string) => call<Root>("add_root", { path }),
  removeRoot: (id: number) => call<void>("remove_root", { id }),
  rescanRoot: (id: number) => call<void>("rescan_root", { id }),
  folderTree: (rootId: number) => call<FolderNode>("folder_tree", { rootId }),

  queryImages: (query: ImageQuery) => call<ImageSummary[]>("query_images", { query }),
  imageDetail: (id: number) => call<ImageDetail>("image_detail", { id }),
  metaGetMany: (ids: number[]) => call<ImageMeta[]>("meta_get_many", { ids }),
  metaSet: (ids: number[], patch: MetaPatch) => call<MetaReport>("meta_set", { ids, patch }),
  metaShiftTime: (ids: number[], seconds: number) => call<MetaReport>("meta_shift_time", { ids, seconds }),
  photoStats: (query: ImageQuery) => call<PhotoStats>("photo_stats", { query }),
  fileTypes: (query: ImageQuery) => call<FileTypeCount[]>("file_types", { query }),
  setRating: (ids: number[], rating: number) => call<void>("set_rating", { ids, rating }),
  setFlag: (ids: number[], flag: number) => call<void>("set_flag", { ids, flag }),
  rejectedSummary: (ids: number[]) => call<RejectedSummary>("rejected_summary", { ids }),
  deleteRejected: (ids: number[], toTrash: boolean) => call<DeleteReport>("delete_rejected", { ids, toTrash }),
  bakeSummary: (ids: number[]) => call<BakeSummary>("bake_summary", { ids }),
  /** Läuft im Hintergrund, Fortschritt per `bake-progress` */
  bakeOriginals: (ids: number[]) => call<void>("bake_originals", { ids }),
  restoreOriginals: (ids: number[]) => call<OriginalsReport>("restore_originals", { ids }),
  /** Wie viele gesicherte Originale würden gelöscht (gleiche Felder wie bei abgelehnten) */
  originalsSummary: (ids: number[]) => call<RejectedSummary>("originals_summary", { ids }),
  deleteOriginals: (ids: number[], toTrash: boolean) => call<DeleteOriginalsReport>("delete_originals", { ids, toTrash }),
  archiveSummary: (path: string) => call<ArchiveSummary>("archive_summary", { path }),
  /** Läuft im Hintergrund, Fortschritt per `archive-progress` */
  archiveFolder: (path: string, quality: ArchiveQuality, toTrash: boolean, removeDuplicates: boolean) =>
    call<void>("archive_folder", { path, quality, toTrash, removeDuplicates }),
  archiveCancel: () => call<void>("archive_cancel"),
  /** Läuft im Hintergrund, Fortschritt per `superres-progress` */
  superresPlan: (ids: number[]) => call<SuperresPlan[]>("superres_plan", { ids }),
  superresStart: (ids: number[]) => call<void>("superres_start", { ids }),
  superresCancel: () => call<void>("superres_cancel"),
  renamePreview: (ids: number[], options: RenameOptions) => call<RenameItem[]>("rename_preview", { ids, options }),
  renameApply: (ids: number[], options: RenameOptions) => call<RenameReport>("rename_apply", { ids, options }),
  addTag: (imageId: number, name: string) => call<ImageTag[]>("add_tag", { imageId, name }),
  removeTag: (imageId: number, name: string) => call<ImageTag[]>("remove_tag", { imageId, name }),

  listProjects: () => call<Project[]>("list_projects"),
  createProject: (name: string, description = "") => call<Project>("create_project", { name, description }),
  updateProject: (id: number, name: string, description: string) =>
    call<Project>("update_project", { id, name, description }),
  deleteProject: (id: number) => call<void>("delete_project", { id }),
  addProjectFolder: (projectId: number, path: string, recursive: boolean) =>
    call<Project>("add_project_folder", { projectId, path, recursive }),
  removeProjectFolder: (projectId: number, path: string) =>
    call<Project>("remove_project_folder", { projectId, path }),

  developLoad: (id: number) => call<DevelopInfo>("develop_load", { id }),
  /** Rendert die Vorschau mit ungespeicherten Parametern und liefert sie als Bild. */
  async developRender(
    id: number,
    params: DevelopParams,
    maxEdge: number,
    overlay: number | null = null,
    overlayRepair: number | null = null,
  ): Promise<Blob> {
    if (!isTauri) return (await loadMock()).developRender(id, params);
    const buf = await tauriInvoke<ArrayBuffer>("develop_render", { id, params, maxEdge, overlay, overlayRepair });
    return new Blob([buf], { type: "image/jpeg" });
  },
  /** Ausschnitt in hoher Auflösung (Zoom). `region` normiert auf das fertige Bild,
   * `scale` = Bildschirm- zu Originalpixel. */
  async developRenderDetail(
    id: number,
    params: DevelopParams,
    region: { x: number; y: number; w: number; h: number },
    scale: number,
  ): Promise<Blob> {
    if (!isTauri) return (await loadMock()).developRender(id, params);
    const buf = await tauriInvoke<ArrayBuffer>("develop_render_detail", { id, params, region, scale });
    return new Blob([buf], { type: "image/jpeg" });
  },
  developAuto: (id: number, params: DevelopParams) => call<AutoTone>("develop_auto", { id, params }),
  /** Automatischer Weißabgleich: [Temperatur, Tönung] */
  developAutoWb: (id: number, params: DevelopParams) => call<AutoWb>("develop_auto_wb", { id, params }),
  developDetectTilt: (id: number, rotate: number, flip: boolean) =>
    call<number | null>("develop_detect_tilt", { id, rotate, flip }),
  developSave: (ids: number[], params: DevelopParams) => call<void>("develop_save", { ids, params }),
  /** Große Bildpuffer im Backend freigeben (beim Verlassen des Entwickelns). */
  developRelease: () => call<void>("develop_release"),
  /** Gespeicherte Einstellungen eines Fotos (ohne es zu laden) */
  developParams: (id: number) => call<DevelopParams>("develop_params", { id }),
  developTransfer: (ids: number[], source: DevelopParams, groups: TransferGroups) =>
    call<void>("develop_transfer", { ids, source, groups }),
  presetList: () => call<Preset[]>("preset_list"),
  presetCreate: (name: string, params: DevelopParams, groups: TransferGroups) =>
    call<Preset[]>("preset_create", { name, params, groups }),
  presetRename: (id: number, name: string) => call<Preset[]>("preset_rename", { id, name }),
  presetDelete: (id: number) => call<Preset[]>("preset_delete", { id }),
  developSnapshot: (id: number, name: string) => call<Edit[]>("develop_snapshot", { id, name }),
  developRestore: (editId: number) => call<DevelopParams>("develop_restore", { editId }),
  developDeleteSnapshot: (id: number, editId: number) =>
    call<Edit[]>("develop_delete_snapshot", { id, editId }),
  /** `dir` null: Unterordner aus den Einstellungen neben dem jeweiligen Original. */
  exportImages: (ids: number[], dir: string | null, options: ExportOptions) =>
    call<void>("export_images", { ids, dir, options }),
  /** Zieldateien, die es schon gibt */
  exportConflicts: (ids: number[], dir: string | null, options: ExportOptions) =>
    call<ExportConflicts>("export_conflicts", { ids, dir, options }),

  docGet: (kind: DocKind, scope: Scope) => call<string | null>("doc_get", { kind, scope }),
  docPut: (kind: DocKind, scope: Scope, json: string) => call<void>("doc_put", { kind, scope, json }),
  docDelete: (kind: DocKind, scope: Scope) => call<void>("doc_delete", { kind, scope }),
  docProjects: (kind: DocKind) => call<number[]>("doc_projects", { kind }),
  aiStatus: () => call<AiStatus>("ai_status"),
  /** Ändert nur die übergebenen Einstellungen */
  aiSetSettings: (settings: Partial<AiSettings>) => call<void>("ai_set_settings", { settings }),
  aiBenchmark: () => call<Benchmark>("ai_benchmark"),
  appRestart: () => call<void>("app_restart"),
  /** `manual`: auf Wunsch geprüft, Fehler kommen dann als Fehler (sonst still „kein Update“) */
  updateCheck: (manual = false) => call<UpdateInfo | null>("update_check", { manual }),
  updateInstall: () => call<void>("update_install"),
  mcpStatus: () => call<McpStatus>("mcp_status"),
  /** Ordner mit eigener Einstellung „Unterordner einbeziehen“: [Pfad, an] */
  folderOptions: () => call<[string, boolean][]>("folder_options"),
  folderSetSubfolders: (path: string, include: boolean) => call<void>("folder_set_subfolders", { path, include }),
  ncStatus: () => call<NcStatus | null>("nc_status"),
  /** Öffnet die Anmeldeseite im Browser; Ergebnis per `nextcloud-login` */
  ncLoginStart: (server: string) => call<void>("nc_login_start", { server }),
  ncLoginCancel: () => call<void>("nc_login_cancel"),
  ncLogout: () => call<void>("nc_logout"),
  ncSetBaseFolder: (folder: string) => call<string>("nc_set_base_folder", { folder }),
  /** Projekt-ID → Freigabelink */
  ncSharedProjects: () => call<Record<number, string>>("nc_shared_projects"),
  ncProjectInfo: (projectId: number) => call<NcProjectInfo>("nc_project_info", { projectId }),
  /** Läuft im Hintergrund; Fortschritt per `nextcloud-progress` */
  ncUploadProject: (projectId: number, options: NcUploadOptions) => call<void>("nc_upload_project", { projectId, options }),
  /** Laufendes Hochladen vor der nächsten Datei beenden */
  ncUploadCancel: () => call<void>("nc_upload_cancel"),
  mcpSetEnabled: (enabled: boolean) => call<McpStatus>("mcp_set_enabled", { enabled }),
  mcpNewToken: () => call<McpStatus>("mcp_new_token"),
  aiDismissNotice: () => call<void>("ai_dismiss_notice"),
  peopleStatus: () => call<PeopleStatus>("people_status"),
  peopleList: () => call<Person[]>("people_list"),
  personFaces: (id: number) => call<FaceInfo[]>("person_faces", { id }),
  imageFaces: (id: number) => call<FaceInfo[]>("image_faces", { id }),
  personRename: (id: number, name: string) => call<number>("person_rename", { id, name }),
  faceAssign: (faceId: number, name: string) => call<number>("face_assign", { faceId, name }),
  faceConfirm: (faceId: number) => call<void>("face_confirm", { faceId }),
  facesConfirm: (faceIds: number[]) => call<number>("faces_confirm", { faceIds }),
  facesOfImages: (ids: number[]) => call<FaceInfo[]>("faces_of_images", { ids }),
  /** Mit Namen: diesen Gesichtern die Person zuordnen; ohne: Zuordnung lösen. */
  facesReassign: (faceIds: number[], name: string | null) => call<number | null>("faces_reassign", { faceIds, name }),
  faceReject: (faceId: number) => call<void>("face_reject", { faceId }),
  faceHide: (faceId: number) => call<void>("face_hide", { faceId }),
  personDelete: (id: number) => call<void>("person_delete", { id }),
  personGroups: () => call<PersonGroup[]>("person_groups"),
  personGroupCreate: (name: string, persons: number[] = []) => call<number>("person_group_create", { name, persons }),
  personGroupRename: (id: number, name: string) => call<number>("person_group_rename", { id, name }),
  personGroupDelete: (id: number) => call<void>("person_group_delete", { id }),
  personSetGroup: (persons: number[], group: number | null) => call<void>("person_set_group", { persons, group }),
  peopleRescan: () => call<void>("people_rescan"),
  /** `strength`: Reglerwert 0–100 (50 = Standard) */
  denoiseStart: (id: number, strength = 50) => call<void>("denoise_start", { id, strength }),
  denoiseCancel: () => call<void>("denoise_cancel"),
  mergeStart: (kind: MergeKind, ids: number[], options: MergeOptions) =>
    call<void>("merge_start", { kind, ids, options }),
  mergeCancel: () => call<void>("merge_cancel"),
  repairCompute: (imageId: number, shapes: MaskShape[], denoise: DevelopParams["denoise"], lens: boolean, method: RepairMethod = "inpaint") =>
    call<string>("repair_compute", { imageId, shapes, denoise, lens, method }),
  retouchAuto: (imageId: number, denoise: DevelopParams["denoise"], lens: boolean, moles: boolean, level: RetouchLevel) =>
    call<RetouchResult>("retouch_auto", { imageId, denoise, lens, moles, level }),
  repairCancel: () => call<void>("repair_cancel"),
  aiDownload: (component: AiComponent = "clip") => call<void>("ai_download", { component }),
  maskSubject: (id: number) => call<MaskResult>("mask_subject", { id }),
  /** Oberfläche für die Neubelichtung schätzen (einmal je Foto) */
  relightMap: (id: number) => call<RelightMap>("relight_map", { id }),
  maskSky: (id: number) => call<MaskResult>("mask_sky", { id }),
  maskPerson: (id: number, part: PersonPart) => call<MaskResult>("mask_person", { id, part }),
  maskAnimal: (id: number, kind: AnimalKind) => call<MaskResult>("mask_animal", { id, kind }),
  developSampleColor: (id: number, x: number, y: number) =>
    call<[number, number, number]>("develop_sample_color", { id, x, y }),
  maskObject: (id: number, points: PromptPoint[], maskId: string | null) =>
    call<MaskResult>("mask_object", { id, points, maskId }),
  aiCancelDownload: () => call<void>("ai_cancel_download"),
  aiRetagAll: () => call<void>("ai_retag_all"),
  semanticSearch: (query: string, scope: Scope, minRating: number | null, exts: string[] | null, edited: boolean | null) =>
    call<ImageSummary[]>("semantic_search", { query, scope, minRating, exts, edited }),
  albumSuggest: (request: { scope: Scope; theme: string; customTheme: string | null; count: number; photos: PhotoSource }) =>
    call<AlbumSuggestion>("album_suggest", { request }),
  albumSuggestCancel: () => call<void>("album_suggest_cancel"),
  /** Schriftfamilien des Betriebssystems (für das Fotoalbum) */
  systemFonts: () => call<string[]>("system_fonts"),
  cullSuggest: (scope: Scope) => call<CullResult>("cull_suggest", { scope }),
  cullSuggestCancel: () => call<void>("cull_suggest_cancel"),
  cullLearn: (decisions: CullDecision[]) => call<void>("cull_learn", { decisions }),
  cullStatus: () => call<CullStatus>("cull_status"),
  cullReset: () => call<void>("cull_reset"),
  styleStatus: () => call<StyleStatus>("style_status"),
  appSettings: () => call<AppSettings>("app_settings"),
  /** Belegter Platz der Großvorschauen in Bytes */
  previewCacheUsage: () => call<number>("preview_cache_usage"),
  memoryStatus: () => call<MemoryStatus>("memory_status"),
  /** Nur die genannten Einstellungen ändern; liefert den neuen Stand */
  appSetSettings: (settings: Partial<AppSettings>) => call<AppSettings>("app_set_settings", { settings }),
  importSetTarget: (target: string | null) => call<void>("import_set_target", { target }),
  styleReset: () => call<void>("style_reset"),
  albumPlaces: (ids: number[]) => call<Record<string, string>>("album_places", { ids }),
  albumExport: (doc: AlbumDoc, path: string) => call<void>("album_export", { doc, path }),
  albumExportCancel: () => call<void>("album_export_cancel"),
  /** Musikdatei für die Diashow (nur in der App) */
  async slideshowMusic(path: string): Promise<Blob> {
    if (!isTauri) throw t("Musik aus Dateien gibt es nur in der App.");
    const buf = await tauriInvoke<ArrayBuffer>("slideshow_music", { path });
    return new Blob([buf]);
  },
  /** Video schreiben: anlegen, Stücke an ihre Position, abschließen (nur in der App) */
  slideshowVideoOpen: (path: string) => call<void>("slideshow_video_open", { path }),
  slideshowVideoWrite: (data: Uint8Array, position: number) =>
    tauriInvoke<void>("slideshow_video_write", data, { headers: { "x-position": String(position) } }),
  slideshowVideoClose: (keep: boolean) => call<void>("slideshow_video_close", { keep }),
};

// --- Zusammenfügen ------------------------------------------------------------

export type MergeKind = "hdr" | "pano" | "focus";

export interface MergeOptions {
  hdr: { align: boolean; deghost: boolean };
  pano: { projection: "cylindrical" | "spherical" | "perspective"; autoCrop: boolean; maxMegapixels: number };
  focus: { align: boolean };
}

export interface MergeProgress {
  stage: string;
  done: number;
  total: number;
  finished: boolean;
  error: string | null;
  imageId: number | null;
  fileName: string | null;
  /** Fotos (1-basiert), die sich nicht ausrichten ließen */
  unaligned?: number[];
}

// --- Ereignisse ---------------------------------------------------------------

/** MCP-Schnittstelle für KI-Agenten */
export interface McpStatus {
  enabled: boolean;
  running: boolean;
  url: string | null;
  token: string;
  /** Programm für die stdio-Brücke (`<command> --mcp`) */
  command: string;
}

/** Neuere Version auf GitHub */
export interface UpdateInfo {
  version: string;
  current: string;
  /** Text des Releases (Markdown) */
  notes: string | null;
  date: string | null;
}

export interface AlbumExportProgress {
  /** Seiten */
  done: number;
  total: number;
  finished: boolean;
  failed: string[];
  error: string | null;
  pdf: string;
  dir: string;
}

/** Nextcloud-Verbindung (nextcloud.rs) */
export interface NcStatus {
  server: string;
  loginName: string;
  /** Ordner, unter dem die Projektordner angelegt werden */
  baseFolder: string;
}

/** Was hochgeladen wird: die Exporte oder die Originale aller Fotos */
export type NcSource = "exports" | "originals";

export interface NcProjectInfo {
  /** Gefundene Export-Dateien des Projekts */
  exports: { files: number; bytes: number };
  /** Originale der Fotos (ohne abgelehnte) */
  originals: { files: number; bytes: number };
  /** Zuletzt gewählt */
  source: NcSource;
  /** Zielordner (zuletzt benutzt, sonst Basisordner/Projektname) */
  folder: string;
  shareUrl: string | null;
}

export interface NcUploadOptions {
  folder: string;
  source: NcSource;
  /** Dateien im Ordner löschen, die es im Projekt nicht mehr gibt */
  removeMissing: boolean;
  /** Öffentlicher Link; null: einen vorhandenen entfernen */
  share: { password: string | null; expire: string | null } | null;
}

export interface NcProgress {
  done: number;
  total: number;
  current: string | null;
  uploaded: number;
  unchanged: number;
  removed: number;
  failed: string[];
  finished: boolean;
  error: string | null;
  shareUrl: string | null;
}

export interface Events {
  "nextcloud-login": { ok: boolean; error: string | null };
  "nextcloud-progress": NcProgress;
  "scan-progress": ScanProgress;
  "library-changed": ScanReport;
  /** Wartung hat Katalogeinträge korrigiert – Liste neu laden */
  "catalog-updated": null;
  /** Aufnahmeorte im Hintergrund ergänzt (GPS aus EXIF, Ortsnamen) */
  "geo-changed": null;
  "thumbs-ready": { ids: number[] };
  "job-error": { message: string };
  "export-progress": ExportProgress;
  "bake-progress": BakeProgress;
  "archive-progress": ArchiveProgress;
  "superres-progress": SuperresProgress;
  "ai-progress": { done: number; total: number; ids: number[] };
  "faces-progress": { done: number; total: number; faces: number; ids: number[] };
  /** Tiererkennung mit BioCLIP: durchgesehene Fotos */
  "animals-progress": { done: number; total: number } | null;
  "ai-download": AiDownloadEvent;
  "repair-progress": { imageId: number; done: number; total: number };
  "merge-progress": MergeProgress;
  "import-scan-progress": { found: number };
  "import-progress": ImportProgress;
  "import-done": ImportDone;
  "update-progress": { done: number; total: number | null; installing: boolean };
  /** Ein KI-Agent hat Bearbeitungen geändert */
  "develop-external": { ids: number[] };
  /** Ein KI-Agent möchte ein Foto zeigen */
  "mcp-show": { id: number; develop: boolean };
  "tags-changed": { ids: number[] };
  "album-progress": { done: number; total: number };
  "cull-progress": { done: number; total: number };
  "album-export-progress": AlbumExportProgress;
  "denoise-progress": {
    imageId: number;
    done: number;
    total: number;
    finished: boolean;
    error: string | null;
    denoiseId: string | null;
  };
}

export async function listen<K extends keyof Events>(event: K, cb: (payload: Events[K]) => void) {
  if (!isTauri) return (await loadMock()).listen(event, cb as (p: unknown) => void);
  return tauriListen<Events[K]>(event, (e) => cb(e.payload));
}

/** Ereignis für die Lebensdauer einer Komponente abonnieren: liefert die
 *  Abmeldung, auch wenn die Komponente schon vor der Anmeldung zerstört wird. */
export function listenWhileMounted<K extends keyof Events>(event: K, cb: (payload: Events[K]) => void): () => void {
  let stopped = false;
  let unlisten: (() => void) | undefined;
  listen(event, cb)
    .then((u) => (stopped ? u() : (unlisten = u)))
    .catch(() => {});
  return () => {
    stopped = true;
    unlisten?.();
    unlisten = undefined;
  };
}

// --- Bilder -------------------------------------------------------------------

let protocolBase: string | null = null;

/** URL des Gesichtsausschnitts (Personen-Ansicht, Infobereich). Im Browser-Mock leer. */
export function faceUrl(faceId: number): string {
  if (!isTauri) return "";
  protocolBase ??= convertFileSrc("", "lw");
  return `${protocolBase}face/${faceId}`;
}

/** URL für Thumbnail, Vorschau oder Original. `version` umgeht den Browser-Cache nach Änderungen. */
const SESSION = Date.now().toString(36);

export function imageUrl(variant: "thumb" | "preview" | "full", id: number, version = 0): string {
  if (!isTauri) return devMock ? devMock.imageUrl(variant, id) : "";
  // convertFileSrc kennt die plattformabhängige Form (lw://localhost/ bzw. http://lw.localhost/).
  protocolBase ??= convertFileSrc("", "lw");
  // `SESSION`: Die Version zählt je Programmstart ab 0 – ohne die Kennung des
  // Starts zeigte die WebView nach einem Neustart ein zwischengespeichertes
  // Bild aus einer früheren Sitzung (vor der letzten Bearbeitung).
  return `${protocolBase}${variant}/${id}?v=${SESSION}.${version}`;
}

/** URL-Vorlage der Kartenkacheln für Leaflet (`{z}/{x}/{y}`). Die App lädt sie
 *  über das Backend (Kennung, Zwischenspeicher); die Browser-Vorschau direkt. */
export function tileUrlTemplate(): string {
  if (!isTauri) return "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
  protocolBase ??= convertFileSrc("", "lw");
  return `${protocolBase}tile/{z}/{x}/{y}.png`;
}

