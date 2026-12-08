// Schnittstelle zum Rust-Kern. Läuft die Oberfläche ohne Tauri im Browser
// (`npm run dev`), springt ein Mock-Backend ein – praktisch fürs UI-Design.

import { invoke as tauriInvoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { mock } from "./mock";
import { t } from "./i18n";
import type { AlbumDoc, AlbumSuggestion, PhotoSource } from "./album";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// --- Typen (spiegeln lumenkorn-core/src/model.rs) ---------------------------

export interface Root {
  id: number;
  path: string;
  name: string;
  imageCount: number;
  lastScan: number | null;
}

export interface FolderNode {
  path: string;
  name: string;
  count: number;
  total: number;
  /** Davon archiviert, samt Unterordnern */
  archived: number;
  children: FolderNode[];
}

export interface ProjectFolder {
  path: string;
  recursive: boolean;
}

export interface Project {
  id: number;
  name: string;
  description: string;
  folders: ProjectFolder[];
  imageCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface ImageSummary {
  id: number;
  path: string;
  fileName: string;
  kind: "raster" | "raw";
  width: number | null;
  height: number | null;
  capturedAt: string | null;
  rating: number;
  flag: number;
  thumbReady: boolean;
  missing: boolean;
  edited: boolean;
  /** Bearbeitung ins Original übernommen, das bisherige Original ist gesichert */
  hasOriginal?: boolean;
  /** Seitenverhältnis nach Drehen und Zuschnitt (nur bearbeitete Fotos) */
  aspect?: number;
  /** Aufnahmeort (fehlt, wenn unbekannt) */
  lat?: number;
  lon?: number;
}

/** Eine Aufnahme auf der Speicherkarte (Hauptdatei plus RAW/JPEG-Partner und .xmp) */
export interface ImportItem {
  id: number;
  name: string;
  extra: string[];
  kind: "raster" | "raw";
  size: number;
  /** ISO ohne Zeitzone, z. B. 2026-10-11T14:32:10 */
  capturedAt: string;
  /** Kein EXIF-Datum – Änderungszeit der Datei */
  dateFromFile: boolean;
  /** Kamera laut EXIF */
  camera: string | null;
  /** Liegt mit gleichem Inhalt schon in der Bibliothek */
  already: boolean;
  newName: string;
}

export interface ImportSettings {
  source: string | null;
  target: string | null;
  deleteAfter: boolean;
}

export interface ImportProgress {
  done: number;
  total: number;
  bytes: number;
  bytesTotal: number;
  current: string;
}

export interface ImportReport {
  imported: number;
  files: number;
  existing: number;
  deleted: number;
  bytes: number;
  failed: [string, string][];
  dirs: string[];
  /** Zeit sollte verschoben werden, aber die Datei enthielt keine Zeitangabe */
  unshifted: number;
  canceled: boolean;
}

/** Geschätzte Abweichung einer Kamerauhr (Sekunden, die addiert werden) */
export interface ShiftEstimate {
  offsetS: number;
  matched: number;
  photos: number;
}

export interface ImportDone {
  report: ImportReport | null;
  error: string | null;
  rootAdded: boolean;
  outsideLibrary: boolean;
}

export interface RejectedSummary {
  count: number;
  bytes: number;
  trashSupported: boolean;
  /** Abgelehnte Fotos mit gesichertem Original: Es wird mit gelöscht */
  originals?: number;
}

/** Einstellungen der Stapel-Umbenennung */
export interface RenameOptions {
  pattern: string;
  start: number;
  digits: number;
  /** nach Aufnahmezeit nummerieren, sonst in der Reihenfolge der Auswahl */
  byCapture: boolean;
}
export interface RenameItem {
  id: number;
  old: string;
  new: string;
  conflict: string | null;
}
export interface RenameReport {
  renamed: { id: number; path: string; fileName: string }[];
}

export interface DeleteReport {
  deleted: number[];
  bytes: number;
  failed: { path: string; error: string }[];
  toTrash: boolean;
}

export interface ImageTag {
  name: string;
  source: "manual" | "ai";
  confidence: number | null;
}

export interface ImageDetail {
  id: number;
  path: string;
  dir: string;
  fileName: string;
  ext: string;
  size: number;
  width: number | null;
  height: number | null;
  capturedAt: string | null;
  camera: string | null;
  lens: string | null;
  iso: number | null;
  exposure: string | null;
  aperture: number | null;
  focalLength: number | null;
  tags: ImageTag[];
  location: Location | null;
  /** Vom Nutzer eingegeben (Metadaten bearbeiten) */
  title?: string | null;
  description?: string | null;
  creator?: string | null;
  copyright?: string | null;
  /** Mindestens ein Feld wurde vom Nutzer geändert */
  metaEdited?: boolean;
}

/** Änderung eines Metadatenfeldes: nichts, auf Wert setzen, Wert aus der Datei */
export type MetaEdit<T> = "keep" | "reset" | { set: T };

export interface MetaPatch {
  title?: MetaEdit<string>;
  description?: MetaEdit<string>;
  creator?: MetaEdit<string>;
  copyright?: MetaEdit<string>;
  /** `JJJJ-MM-TTThh:mm:ss` */
  capturedAt?: MetaEdit<string>;
  camera?: MetaEdit<string>;
  lens?: MetaEdit<string>;
  iso?: MetaEdit<number>;
  /** „1/250“ oder Sekunden */
  exposure?: MetaEdit<string>;
  aperture?: MetaEdit<number>;
  focalLength?: MetaEdit<number>;
}

/** Feld eines Fotos: gültiger Wert, Wert in der Datei, überschrieben? */
export interface MetaField<T> {
  value: T | null;
  file: T | null;
  overridden: boolean;
}

export interface ImageMeta {
  id: number;
  title: MetaField<string>;
  description: MetaField<string>;
  creator: MetaField<string>;
  copyright: MetaField<string>;
  capturedAt: MetaField<string>;
  camera: MetaField<string>;
  lens: MetaField<string>;
  iso: MetaField<number>;
  exposure: MetaField<string>;
  aperture: MetaField<number>;
  focalLength: MetaField<number>;
}

export interface MetaReport {
  changed: number[];
  failed: { id: number; path: string; error: string }[];
}

/** Aufnahmeort eines Fotos */
export interface Location {
  lat: number;
  lon: number;
  /** Ortsname, sobald ermittelt */
  place: string | null;
  /** Vom Nutzer gesetzt (sonst GPS der Kamera) */
  manual: boolean;
}

/** Ort aus einem zeitgleichen Foto */
export interface TimeMatch {
  id: number;
  refId: number;
  lat: number;
  lon: number;
  place: string | null;
  /** Abstand zum Partnerfoto in Sekunden (nach Abgleich der Uhren) */
  deltaS: number;
}

/** Abweichung der Uhr einer Kamera gegenüber den Fotos mit Ort */
export interface CameraOffset {
  camera: string | null;
  offsetS: number;
  estimated: boolean;
  /** Schätzung nicht eindeutig: Fotos anderer Geräte nicht zugeordnet */
  uncertain: boolean;
  matched: number;
  photos: number;
}

export interface TimeSuggestions {
  matches: TimeMatch[];
  offsets: CameraOffset[];
  withoutTime: number;
  candidates: number;
}

/** Übernommener Vorschlag */
export interface LocationItem {
  id: number;
  lat: number;
  lon: number;
  place: string | null;
}

/** Treffer der Ortssuche (OpenStreetMap) */
export interface PlaceHit {
  name: string;
  display: string;
  lat: number;
  lon: number;
  /** [Süd, Nord, West, Ost] */
  bbox: [number, number, number, number] | null;
}

/** Aussortier-Assistent: Gründe für einen Vorschlag */
export type CullReason = "series" | "blur" | "eyes" | "exposure" | "accident";

export interface CullFinding {
  reason: CullReason;
  /** 0…1; vorgeschlagen ab der Schwelle des Grundes */
  severity: number;
}

export interface CullItem {
  id: number;
  capturedAt: string | null;
  /** Serie (ab zwei Fotos) und Platz darin (0 = bestes) */
  series?: number;
  rank: number;
  /** Bleibt in der Serie */
  keep: boolean;
  /** Sterne, Pick oder bearbeitet – nie vorgeschlagen */
  protected: boolean;
  /** Schwerster zuerst */
  findings: CullFinding[];
}

export interface CullResult {
  items: CullItem[];
  /** Gelernte Schwelle je Grund bei Strenge „normal“ */
  thresholds: Record<CullReason, number>;
  analyzed: number;
  eyesChecked: boolean;
  clipUsed: boolean;
}

export interface CullDecision {
  id: number;
  reason: CullReason;
  severity: number;
  reject: boolean;
}

export interface CullStatus {
  /** Lernbeispiele insgesamt */
  samples: number;
  /** Davon Entscheidungen ohne den Assistenten */
  hand: number;
  /** Fotos, deren Entscheidung noch ausgewertet wird */
  pending: number;
  base: number;
  reasons: { reason: CullReason; samples: number; rejected: number; threshold: number }[];
}

export type Scope =
  | { type: "all" }
  | { type: "folder"; path: string; recursive: boolean }
  | { type: "project"; id: number }
  | { type: "person"; id: number };

export interface Person {
  id: number;
  /** null: automatisch gebildete, unbenannte Gruppe */
  name: string | null;
  faceCount: number;
  /** davon nur vorgeschlagen */
  suggested: number;
  imageCount: number;
  coverFace: number | null;
  /** Personengruppe (Familie, Freunde …) */
  groupId: number | null;
}
/** Gruppe von Personen, z. B. „Familie“ */
export interface PersonGroup {
  id: number;
  name: string;
}
export interface FaceInfo {
  id: number;
  imageId: number;
  /** x, y, Breite, Höhe – normiert auf das unbearbeitete Bild */
  rect: [number, number, number, number];
  score: number;
  personId: number | null;
  personName: string | null;
  confirmed: boolean;
}
export interface PeopleStatus {
  ready: boolean;
  downloadSize: number;
  enabled: boolean;
  analyzed: number;
  total: number;
  faces: number;
  error: string | null;
}

export type SortOrder = "capturedAsc" | "capturedDesc" | "nameAsc" | "ratingDesc";

export interface ImageQuery {
  scope: Scope;
  sort?: SortOrder;
  search?: string | null;
  minRating?: number | null;
  /** Nur diese Endungen (klein, ohne Punkt) */
  exts?: string[] | null;
  /** Nur bearbeitete (true) bzw. unbearbeitete (false) Fotos */
  edited?: boolean | null;
}

/** Anzahl Fotos je Eintrag */
export interface LabelCount {
  label: string;
  count: number;
}
export interface ValueCount {
  value: number;
  count: number;
}
export interface FileTypeCount {
  ext: string;
  kind: "raw" | "raster";
  count: number;
}
/** Statistik der Fotos einer Ansicht */
export interface PhotoStats {
  total: number;
  raw: number;
  edited: number;
  withLocation: number;
  first: string | null;
  last: string | null;
  /** Fotos mit 0 bis 5 Sternen */
  ratings: number[];
  cameras: LabelCount[];
  lenses: LabelCount[];
  focalLengths: ValueCount[];
  apertures: ValueCount[];
  isos: ValueCount[];
  exposures: LabelCount[];
  fileTypes: FileTypeCount[];
  /** „JJJJ-MM“ */
  months: LabelCount[];
  /** 24 Werte, Stunde 0–23 */
  hours: number[];
  keywords: LabelCount[];
  people: LabelCount[];
  countries: LabelCount[];
}

export interface ScanReport {
  rootId: number;
  added: number;
  updated: number;
  moved: number;
  missing: number;
  unchanged: number;
  /** Ordnerstruktur geändert (auch Ordner ohne Fotos) */
  foldersChanged: boolean;
  /** Übersprungene Bilder in nicht unterstützten Formaten: [Endung, Anzahl] */
  unsupported: [string, number][];
  /** Nicht lesbare Ordner/Dateien (z. B. fehlende Berechtigung) */
  unreadable: number;
  /** Vom Nutzer ausgelöst („Neu einlesen“) */
  requested: boolean;
}

export interface ScanProgress {
  rootId: number;
  phase: "walking" | "reading" | "writing";
  done: number;
  total: number;
}

export interface Hsl {
  hue: number[];
  saturation: number[];
  luminance: number[];
}

/** Spiegelt lumenkorn-develop/src/params.rs */
export interface DevelopParams {
  version: number;
  temperature: number;
  tint: number;
  /** Lichtfarbe in Kelvin (RAWs), 0 = wie aufgenommen */
  kelvin: number;
  exposure: number;
  /** Lichterschutz der Kamera ausgleichen (Canon ALO, Fuji DR …); alte Bearbeitungen: aus */
  highlightCompensation: boolean;
  contrast: number;
  highlights: number;
  shadows: number;
  whites: number;
  blacks: number;
  clarity: number;
  /** Dunst entfernen (positiv) bzw. hinzufügen (negativ), −100…100 */
  dehaze: number;
  vibrance: number;
  saturation: number;
  sharpen: number;
  /** HSL je Farbbereich (Rot, Orange, Gelb, Grün, Aquamarin, Blau, Lila, Magenta), −100…100 */
  hsl: Hsl;
  /** Tönung nach Tonwertbereichen (Farbräder) */
  colorGrade: ColorGrade;
  /** Gradationskurve (RGB und je Kanal), nach dem Color Grading */
  toneCurve: ToneCurve;
  /** Schwarzweiß (nach HSL und lokalen Anpassungen; Color Grading tont danach) */
  monochrome: boolean;
  rotate: number;
  flipHorizontal: boolean;
  /** Geraderichten in Grad, im Uhrzeigersinn positiv */
  straighten: number;
  /** Perspektive senkrecht −100…100 (positiv: oberer Rand breiter) */
  perspectiveVertical: number;
  /** Perspektive waagerecht −100…100 (positiv: rechter Rand höher) */
  perspectiveHorizontal: number;
  crop: { x: number; y: number; w: number; h: number } | null;
  /** Objektivkorrektur aus den Daten der Kamera (falls das RAW welche enthält) */
  lensCorrection: boolean;
  masks: MaskLayer[];
  /** KI-Rauschreduzierung: Verweis auf die zwischengespeicherte Fassung */
  denoise: { id: string; amount: number } | null;
  repairs: RepairLayer[];
  /** Neubelichtung: zusätzliche Lampen */
  relight: Relight;
}

/** Neubelichtung (params.rs: `Relight`) */
export interface Relight {
  /** ID der Oberflächenkarte; null = noch nicht berechnet */
  map: string | null;
  /** Brennweite der Karte (lange Bildkante = 1) */
  focal: number;
  /** Vorhandenes Licht in Blendenstufen, −5…0 */
  ambient: number;
  lights: Light[];
}

/** Eine Lampe der Neubelichtung; Lage normiert wie bei Masken */
export interface Light {
  id: string;
  name: string;
  enabled: boolean;
  /** Beleuchteter Punkt, 0…1 */
  targetX: number;
  targetY: number;
  /** Lage der Lampe im Bild, −1…2 */
  x: number;
  y: number;
  /** Meter vor dem Ziel (zur Kamera hin), negativ = dahinter, −5…10 */
  distance: number;
  /** Stärke in Blendenstufen, −4…4 */
  power: number;
  /** Lichtfarbe in Kelvin, 2000…12000 (5500 neutral) */
  kelvin: number;
  /** Farbe aus `rgb` statt aus `kelvin` */
  useRgb: boolean;
  /** Frei gewählte Farbe, sRGB 0…255; wirkt wie eine Farbfolie (Weiß = 5500 K) */
  rgb: [number, number, number];
  /** Weichheit 0…100 (auch Größe der Lampe: Schattenrand) */
  softness: number;
  /** Wirft Schlagschatten */
  shadows: boolean;
}

/** Höchstzahl der Lampen (params.rs: `MAX_LIGHTS`) */
export const MAX_LIGHTS = 8;

/** Ergebnis von „Oberfläche berechnen“ */
export interface RelightMap {
  map: string;
  focal: number;
}

/** Ein Farbrad des Color Gradings (params.rs: GradeWheel). */
export interface GradeWheel {
  /** Farbton in Grad, 0…360 (0 = Rot) */
  hue: number;
  /** Stärke der Tönung, 0…100 */
  saturation: number;
  /** Helligkeit des Bereichs, −100…100 */
  luminance: number;
}

export type GradeRange = "shadows" | "midtones" | "highlights" | "global";

export interface ColorGrade {
  shadows: GradeWheel;
  midtones: GradeWheel;
  highlights: GradeWheel;
  global: GradeWheel;
  /** Weichheit der Übergänge, 0…100 (Standard 50) */
  blending: number;
  /** Grenze zwischen Tiefen und Lichtern, −100…100 */
  balance: number;
}

/** Gradationskurve (params.rs: ToneCurve). Punkte [x, y] 0…1 auf den
 * sRGB-kodierten Werten, nach x sortiert; leer = unverändert. */
export interface ToneCurve {
  rgb: [number, number][];
  red: [number, number][];
  green: [number, number][];
  blue: [number, number][];
  /** RGB-Kurve auf die Helligkeit: Farbton und Sättigung bleiben */
  preserveColors: boolean;
}

const NEUTRAL_WHEEL: GradeWheel = { hue: 0, saturation: 0, luminance: 0 };

/** Welche Teile einer Bearbeitung beim Kopieren/Übertragen mitgehen. */
export interface TransferGroups {
  /** Weißabgleich, Licht, Farbe, Klarheit, Schärfen – alle feinen Gruppen */
  basic: boolean;
  /** Masken ohne KI-Masken */
  masks: boolean;
  /** Zuschnitt, Drehen, Spiegeln, Geraderichten */
  geometry: boolean;
  /** Temperatur, Tönung */
  whiteBalance: boolean;
  /** Belichtung, Kontrast, Lichter, Tiefen, Weiß, Schwarz */
  light: boolean;
  /** Dynamik, Sättigung */
  color: boolean;
  hsl: boolean;
  colorGrade: boolean;
  /** Klarheit, Dunst entfernen, Schärfen */
  details: boolean;
}

/** Keine Gruppe – Ausgangspunkt für eigene Auswahl (immer vollständig senden:
 *  im Backend ist `basic` ohne Angabe an). */
export const NO_GROUPS: TransferGroups = {
  basic: false, masks: false, geometry: false,
  whiteBalance: false, light: false, color: false, hsl: false, colorGrade: false, details: false,
};

/** Benannte Einstellungen, anwendbar auf beliebige Fotos (nur `groups`). */
export interface Preset {
  id: number;
  name: string;
  params: DevelopParams;
  groups: TransferGroups;
  createdAt: number;
}

/** Koordinaten normiert auf das aufrechte Original (vor Drehen/Zuschnitt). */
export interface PromptPoint {
  x: number;
  y: number;
  positive: boolean;
}

export interface Stroke {
  points: [number, number][];
  /** relativ zur längeren Bildkante */
  radius: number;
  feather: number;
  opacity: number;
  erase: boolean;
}

/** Pipettenklick: Stelle (normiert, Originalausrichtung) und Farbe (Oklab) */
export interface ColorSample {
  x: number;
  y: number;
  lab: [number, number, number];
}

/** Oklab → sRGB-Hex für die Anzeige gemessener Farben (Farbfelder). */
export function oklabToCss([L, a, b]: [number, number, number]): string {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const lin = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
  // Quellbilder sind linear und oft dunkel: auf die hellste Komponente normieren
  const peak = Math.max(...lin, 1e-6);
  const scale = peak > 1 ? 1 / peak : 1;
  const enc = (v: number) => {
    const x = Math.min(1, Math.max(0, v * scale));
    const g = x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055;
    return Math.round(g * 255).toString(16).padStart(2, "0");
  };
  return `#${lin.map(enc).join("")}`;
}

export type MaskShape =
  | { type: "linear"; x0: number; y0: number; x1: number; y1: number; invert?: boolean; subtract?: boolean }
  | {
      type: "radial";
      cx: number;
      cy: number;
      rx: number;
      ry: number;
      angle?: number;
      feather?: number;
      invert?: boolean;
      subtract?: boolean;
    }
  | { type: "brush"; strokes: Stroke[]; subtract?: boolean }
  | {
      /** Farbbereich (Pipette): gemessene Farben in Oklab, Toleranz 0…100 */
      type: "color";
      samples: ColorSample[];
      range: number;
      invert?: boolean;
      subtract?: boolean;
    }
  | {
      type: "raster";
      maskId: string;
      /** `person:<Teil>` bzw. `animal:<Art>` für Personen und Tiere */
      kind: "subject" | "sky" | "object" | `person:${PersonPart}` | `animal:${AnimalKind}`;
      prompt?: PromptPoint[];
      invert?: boolean;
      subtract?: boolean;
    };

/** Teil einer Person für eine Maske */
export type PersonPart = "person" | "face" | "hair" | "bodySkin" | "clothes" | "eyes" | "iris" | "brows" | "lips";
/** Tierart für eine Maske */
export type AnimalKind = "all" | "bird" | "mammal" | "reptile";

export interface LocalAdjust {
  exposure: number;
  contrast: number;
  highlights: number;
  shadows: number;
  temperature: number;
  tint: number;
  saturation: number;
  clarity: number;
}

export const NEUTRAL_LOCAL: LocalAdjust = {
  exposure: 0,
  contrast: 0,
  highlights: 0,
  shadows: 0,
  temperature: 0,
  tint: 0,
  saturation: 0,
  clarity: 0,
};

export interface MaskLayer {
  id: string;
  name: string;
  enabled: boolean;
  shapes: MaskShape[];
  adjust: LocalAdjust;
}

/** KI-Reparatur: Auswahl wie bei Masken, Ergebnis als gespeicherter Flicken. */
export interface RepairLayer {
  id: string;
  name: string;
  enabled: boolean;
  shapes: MaskShape[];
  /** ID des berechneten Flickens; null = noch nicht berechnet */
  result: string | null;
  /** Fingerabdruck der Auswahl beim Berechnen */
  resultKey: string | null;
  /** Flicken auf dem objektivkorrigierten Bild berechnet */
  lens?: boolean;
  /** Womit gefüllt wird: KI (LaMa, Standard) oder Haut ausbessern (Retusche) */
  method?: RepairMethod;
}

export type RepairMethod = "inpaint" | "heal";

/** Wie gründlich „Hautunreinheiten entfernen“ sucht */
export type RetouchLevel = "gentle" | "normal" | "thorough";

/** Ergebnis von „Hautunreinheiten entfernen“ */
export interface RetouchResult {
  /** Gefundene Gesichter, die groß genug für die Suche sind */
  faces: number;
  /** Gefundene Unreinheiten und Muttermale (auch nicht ausgebesserte) */
  blemishes: number;
  moles: number;
  /** Die ausgebesserten Stellen als Auswahl */
  shapes: MaskShape[];
  /** ID des Flickens; null, wenn nichts auszubessern war */
  result: string | null;
}

export interface MaskResult {
  maskId: string;
  coverage: number;
}

export const DEFAULT_PARAMS: DevelopParams = {
  version: 1,
  temperature: 0,
  tint: 0,
  kelvin: 0,
  exposure: 0,
  highlightCompensation: true,
  contrast: 0,
  highlights: 0,
  shadows: 0,
  whites: 0,
  blacks: 0,
  clarity: 0,
  dehaze: 0,
  vibrance: 0,
  saturation: 0,
  sharpen: 0,
  hsl: { hue: [0, 0, 0, 0, 0, 0, 0, 0], saturation: [0, 0, 0, 0, 0, 0, 0, 0], luminance: [0, 0, 0, 0, 0, 0, 0, 0] },
  monochrome: false,
  colorGrade: {
    shadows: { ...NEUTRAL_WHEEL },
    midtones: { ...NEUTRAL_WHEEL },
    highlights: { ...NEUTRAL_WHEEL },
    global: { ...NEUTRAL_WHEEL },
    blending: 50,
    balance: 0,
  },
  toneCurve: { rgb: [], red: [], green: [], blue: [], preserveColors: true },
  rotate: 0,
  flipHorizontal: false,
  straighten: 0,
  perspectiveVertical: 0,
  perspectiveHorizontal: 0,
  crop: null,
  lensCorrection: true,
  masks: [],
  denoise: null,
  repairs: [],
  relight: { map: null, focal: 1, ambient: 0, lights: [] },
};

/**
 * Spiegelt `DevelopParams::transfer_from` (params.rs): überträgt die gewählten
 * Gruppen von `src` auf `target`. KI-Rauschreduzierung, KI-Reparaturen,
 * KI-Masken und die Neubelichtung hängen an Dateien des Ursprungsfotos und
 * gehen nie mit.
 */
export function transferParams(target: DevelopParams, src: DevelopParams, g: TransferGroups): DevelopParams {
  const out: DevelopParams = JSON.parse(JSON.stringify(target));
  const copy = (keys: readonly (keyof DevelopParams)[]) => {
    for (const k of keys) (out as unknown as Record<string, unknown>)[k] = src[k];
  };
  if (g.basic || g.whiteBalance) copy(["temperature", "tint", "kelvin"]);
  if (g.basic || g.light) {
    copy(["exposure", "highlightCompensation", "contrast", "highlights", "shadows", "whites", "blacks"]);
    out.toneCurve = JSON.parse(JSON.stringify(src.toneCurve ?? DEFAULT_PARAMS.toneCurve));
  }
  if (g.basic || g.color) copy(["vibrance", "saturation", "monochrome"]);
  if (g.basic || g.details) copy(["clarity", "dehaze", "sharpen"]);
  if (g.basic || g.hsl) out.hsl = JSON.parse(JSON.stringify(src.hsl ?? DEFAULT_PARAMS.hsl));
  if (g.basic || g.colorGrade) out.colorGrade = JSON.parse(JSON.stringify(src.colorGrade ?? DEFAULT_PARAMS.colorGrade));
  if (g.masks) {
    // Eigene KI-Masken bleiben, die übrigen ersetzen die übertragbaren der Quelle
    const isAi = (m: MaskLayer) => m.shapes.some((s) => s.type === "raster");
    out.masks = [...out.masks.filter(isAi), ...JSON.parse(JSON.stringify(src.masks.filter((m) => !isAi(m))))];
  }
  if (g.geometry) {
    out.rotate = src.rotate;
    out.flipHorizontal = src.flipHorizontal;
    out.straighten = src.straighten;
    out.perspectiveVertical = src.perspectiveVertical ?? 0;
    out.perspectiveHorizontal = src.perspectiveHorizontal ?? 0;
    out.crop = src.crop ? { ...src.crop } : null;
  }
  return out;
}

export interface Edit {
  id: number;
  imageId: number;
  name: string;
  params: DevelopParams;
  isCurrent: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface DevelopInfo {
  params: DevelopParams;
  fullWidth: number;
  fullHeight: number;
  raw: boolean;
  snapshots: Edit[];
  /** Korrekturdaten der Kamera; null = keine */
  lens: LensSummary | null;
  /** Farbtemperatur des Kamera-Weißabgleichs (RAWs); null = nur relativer Weißabgleich */
  asShotKelvin: number | null;
  /** Die gespeicherte Bearbeitung ließ sich nicht lesen (liegt unverändert in einem Schnappschuss) */
  unreadable?: boolean;
}

/** Vorschlag des automatischen Weißabgleichs (`kelvin` 0: relativ) */
export interface AutoWb {
  temperature: number;
  tint: number;
  kelvin: number;
}

/** Vorschlag von „Auto“ für die Tonregler */
export interface AutoTone {
  exposure: number;
  contrast: number;
  highlights: number;
  shadows: number;
  whites: number;
  blacks: number;
  vibrance: number;
  /** nur nach gelerntem Stil gesetzt */
  saturation?: number;
  clarity?: number;
  dehaze?: number;
  sharpen?: number;
  /** Auto wurde nach dem gelernten Stil angepasst */
  style?: { stage: number; samples: number; group: string };
}

/** Was die Korrekturdaten eines RAWs abdecken */
export type LensSource = "sony" | "panasonic" | "dng" | "lensfun";
export interface LensSummary {
  distortion: LensSource | null;
  chromatic: LensSource | null;
  vignetting: LensSource | null;
  /** Objektiv laut Lensfun */
  lens: string | null;
}

export type ExportFormat = "jpeg" | "tiff16" | "png" | "dng";

export interface ExportOptions {
  format: ExportFormat;
  /** Mehrere Formate auf einmal (z. B. DNG und JPEG) */
  formats?: ExportFormat[];
  /** DNG mit Bearbeitung (sonst das unbearbeitete Original) */
  dngEdited?: boolean;
  /** Zieldatei gibt es schon: zusätzlich (-2), überschreiben oder überspringen */
  onConflict?: "rename" | "overwrite" | "skip";
  quality: number;
  longEdge: number | null;
}

/** Zieldateien eines Exports, die es schon gibt (`develop.rs::ExportConflicts`) */
export interface ExportConflicts {
  /** Dateinamen */
  names: string[];
  /** Davon Fotos der Bibliothek, die „Überschreiben“ ersetzen würde */
  library: number;
  /** Davon Fotos dieses Exports selbst: Sie werden nie überschrieben */
  sources: number;
}

export interface ExportProgress {
  done: number;
  total: number;
  current: string | null;
  failed: string[];
  /** Schon vorhandene Dateien, die behalten wurden */
  skipped: number;
  finished: boolean;
  dir: string;
}

/** Vor „Bearbeitung ins Original übernehmen“: was geht und was nicht (`originals.rs`) */
export interface BakeSummary {
  ready: number;
  raw: number;
  unsupported: number;
  unedited: number;
  missing: number;
}

export interface BakeProgress {
  done: number;
  total: number;
  current: string | null;
  failed: string[];
  /** Übernommene Fotos */
  baked: number[];
  finished: boolean;
}

/** Fortschritt der Super-Auflösung */
export interface SuperresProgress {
  done: number;
  total: number;
  current: string | null;
  /** Kacheln des laufenden Fotos */
  tilesDone: number;
  tilesTotal: number;
  /** Neue Fotos im Katalog */
  created: number[];
  failed: string[];
  finished: boolean;
  cancelled: boolean;
}

/** Was beim Vergrößern eines Fotos entsteht (`superres_plan`) */
export interface SuperresPlan {
  id: number;
  /** Größe nach Drehen und Zuschnitt vorher und im Ergebnis; `null` ohne Bildmaße */
  before: [number, number] | null;
  after: [number, number] | null;
  /** Pixel, die das Modell rechnet (Zuschnitt mit Rand bzw. ganzes Foto) */
  inputPixels: number | null;
  /** Nur der Zuschnitt wird vergrößert */
  cropped: boolean;
  /** Zugeschnitten, aber mit Perspektivkorrektur: das ganze Foto */
  perspective: boolean;
  tooLarge: boolean;
}

/** Wie stark beim Archivieren komprimiert wird */
export type ArchiveQuality = "high" | "balanced" | "small";

/** Noch zu archivierende Fotos: Anzahl je Art, Größe vorher und geschätzt danach */
export interface ArchiveCounts {
  /** Je Art (RAW enthält lineare EXR) */
  raw: number;
  jpeg: number;
  other: number;
  /** Größe der noch zu archivierenden Dateien */
  bytes: number;
  /** Geschätzte Größe danach, je Stufe */
  estimate: Record<ArchiveQuality, number>;
}

/** Vor dem Archivieren: was im Ordner (samt Unterordnern) liegt */
export interface ArchiveSummary extends ArchiveCounts {
  photos: number;
  /** Schon archiviert, Größe davor und jetzt */
  archived: number;
  archivedBefore: number;
  archivedAfter: number;
  trashSupported: boolean;
  /** Doppelte Dateien laut Katalog (der ganze Inhalt wird erst beim Archivieren geprüft); `null`: keine */
  duplicates: ArchiveDuplicates | null;
}

export interface ArchiveDuplicates {
  /** Dateien, die wegfielen, und ihre Größe */
  count: number;
  bytes: number;
  /** Welche geht und welche bleibt, Pfade relativ zum Ordner (höchstens 200) */
  files: { remove: string; keep: string }[];
  /** Was ohne sie zu archivieren bliebe */
  remaining: ArchiveCounts;
}

export interface ArchiveProgress {
  done: number;
  total: number;
  current: string | null;
  failed: string[];
  /** Ersetzte Fotos */
  archived: number;
  /** Lohnte nicht, Original bleibt */
  kept: number;
  /** Größe der ersetzten Fotos vorher und nachher */
  before: number;
  after: number;
  /** Gerade werden doppelte Dateien geprüft; `done`/`total` zählen dann Dateien */
  checking: boolean;
  /** Entfernte doppelte Dateien und ihre Größe */
  duplicates: number;
  duplicateBytes: number;
  finished: boolean;
  cancelled: boolean;
}

export interface OriginalsReport {
  done: number[];
  failed: string[];
}

export interface DeleteOriginalsReport {
  deleted: number[];
  bytes: number;
  failed: string[];
  toTrash: boolean;
}

export type Backend = "cpu" | "webgpu" | "directml";
export type AccelPreference = "auto" | Backend;
export interface AiSettings {
  /** Hauptschalter: aus = keine KI-Modelle, keine Analyse im Hintergrund */
  enabled: boolean;
  autoTag: boolean;
  accel: AccelPreference;
  developGpu: boolean;
  faces: boolean;
  /** „Auto“ lernt aus den Bearbeitungen */
  learnStyle: boolean;
  /** Beim Start nicht mehr nach der GPU-Unterstützung für die KI fragen */
  gpuPromptDeclined: boolean;
}

/** Allgemeine Einstellungen (einstellungen.json) */
export interface AppSettings {
  /** Karte, Ortssuche und Ortsnamen über OpenStreetMap */
  mapEnabled: boolean;
  /** Exportziel ohne gewählten Ordner, relativ zum Ordner des Originals */
  exportSubfolder: string;
  /** Unterordner in die Bibliothek aufnehmen (Standard; je Ordner änderbar) */
  includeSubfolders: boolean;
  /** Höchstens so viele GB Großvorschauen auf der Platte */
  previewCacheGb: number;
  /** Speicher-Sparmodus: automatisch (bis 8 GB Arbeitsspeicher), an oder aus */
  memorySaver: MemorySaver;
}

export type MemorySaver = "auto" | "on" | "off";

export interface MemoryStatus {
  /** Eingebauter Arbeitsspeicher in Bytes (null: unbekannt) */
  total: number | null;
  /** Sparmodus gerade wirksam */
  lowMemory: boolean;
}

/** Stand von „Auto nach deinem Stil“ */
export interface StyleStatus {
  enabled: boolean;
  samples: number;
  toneSamples: number;
  pending: number;
  summary: {
    samples: number;
    stage2: boolean;
    stage3: boolean;
    stage4: boolean;
    /** je Kamera: gelernter Ausgleich der sieben Tonregler und Werte der weiteren Regler */
    groups: { group: string; samples: number; tone: number[]; extra: (number | null)[]; adaptive: boolean[] }[];
  };
}
export interface DevelopGpuStatus {
  enabled: boolean;
  /** null: Erkennung läuft noch */
  available: boolean | null;
  info: { name: string; backend: string; kind: string; driver: string } | null;
  error: string | null;
}
export interface GpuRuntime {
  backend: Backend;
  label: string;
  version: string;
  installed: boolean;
  downloadSize: number;
}
export interface GpuDevice {
  vendor: string;
  name: string;
  memory: number | null;
  discrete: boolean | null;
}
export interface AccelStatus {
  active: {
    library: Backend | null;
    gpuEnabled: boolean;
    gpuError: string | null;
    placements: { model: string; gpu: boolean }[];
  };
  devices: GpuDevice[];
  restartRequired: boolean;
  develop: DevelopGpuStatus;
}
export interface Benchmark {
  gpu: boolean;
  backend: string;
  size: number;
  seconds: number;
  seconds24mp: number;
}

export interface AiStatus {
  runtimePath: string | null;
  runtimeDownloadable: boolean;
  modelReady: boolean;
  missing: string[];
  downloadSize: number;
  modelDir: string;
  masksReady: boolean;
  /** KI-Himmelsmodell installiert */
  skyReady: boolean;
  /** Personen und Tiere (OWLv2, Selfie Multiclass, Face Mesh, SAM 2.1) installiert */
  partsReady: boolean;
  /** Segment Anything 2.1 („Objekt per Klick“) installiert */
  samReady: boolean;
  repairReady: boolean;
  repairDownloadSize: number;
  /** Tierarten genauer (BioCLIP 2) installiert */
  animalsReady: boolean;
  animalsDownloadSize: number;
  masksDownloadSize: number;
  denoiseReady: boolean;
  denoiseDownloadSize: number;
  /** Super-Auflösung installiert (lokal erzeugtes Modell) */
  upscaleReady: boolean;
  upscaleDownloadSize: number;
  /** Oberflächenmodell für die Neubelichtung (MoGe-2) installiert */
  relightReady: boolean;
  relightDownloadSize: number;
  gpuRuntimes: GpuRuntime[];
  accel: AccelStatus;
  /** Lumenkorn ist beim letzten Start abgestürzt – was wurde abgeschaltet */
  crashNotice: string | null;
  /** Tiererkennung mit BioCLIP (`null` ohne BioCLIP) */
  animalsProgress: { done: number; total: number } | null;
  downloading: boolean;
  loaded: boolean;
  error: string | null;
  analyzed: number;
  total: number;
  settings: AiSettings;
}

/** Art eines gespeicherten Dokuments (siehe `lib/docs.ts`) */
export type DocKind = "album" | "slideshow";

export type AiComponent = "clip" | "masks" | "denoise" | "faces" | "repair" | "animals" | "upscale" | "relight" | Backend;

export interface AiDownloadEvent {
  progress: { item: string; index: number; count: number; done: number; total: number | null } | null;
  /** Was gerade geladen wird */
  component: AiComponent | null;
  /** Was danach noch drankommt */
  queued: AiComponent[];
  /** `component` ist fertig (mit `error` gescheitert) */
  finished: boolean;
  error: string | null;
}

export interface AppInfo {
  version: string;
  platform: string;
  dataDir: string;
  /** Katalog von einer neueren Version: Meldung, sonst null */
  catalogTooNew: string | null;
}

// --- Aufrufe ------------------------------------------------------------------

function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return isTauri ? tauriInvoke<T>(cmd, args) : mock.invoke<T>(cmd, args);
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
    if (!isTauri) return mock.importPreview(id);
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
    if (!isTauri) return mock.developRender(id, params);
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
    if (!isTauri) return mock.developRender(id, params);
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
  if (!isTauri) return mock.listen(event, cb as (p: unknown) => void);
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
  if (!isTauri) return mock.imageUrl(variant, id);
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

// --- Ordnerauswahl ------------------------------------------------------------

/** Speichern-Dialog für eine PDF-Datei. `null`, wenn abgebrochen oder nicht verfügbar. */
export async function pickPdfTarget(title: string, name: string, dir: string | null = null): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    // Mit Standardordner (Einstellungen) dort vorschlagen
    const sep = dir && dir.includes("/") && !dir.includes("\\") ? "/" : "\\";
    const defaultPath = dir ? `${dir.replace(/[\\/]+$/, "")}${sep}${name}.pdf` : `${name}.pdf`;
    const res = await save({ title, defaultPath, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    return typeof res === "string" ? res : null;
  } catch {
    return null;
  }
}

/** Speichern-Dialog für ein Video (MP4). `null`, wenn abgebrochen oder nicht verfügbar. */
export async function pickVideoTarget(title: string, name: string): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const res = await save({ title, defaultPath: `${name}.mp4`, filters: [{ name: t("Video (MP4)"), extensions: ["mp4"] }] });
    return typeof res === "string" ? res : null;
  } catch {
    return null;
  }
}

/** Musikdateien wählen (Diashow, mehrere). Leer, wenn abgebrochen oder nicht verfügbar. */
export async function pickMusicFiles(title: string): Promise<string[]> {
  if (!isTauri) return [];
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({
      title,
      multiple: true,
      filters: [{ name: t("Musik"), extensions: ["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus"] }],
    });
    return Array.isArray(res) ? res : typeof res === "string" ? [res] : [];
  } catch {
    return [];
  }
}

/** Öffnet den Ordnerdialog. Liefert `null`, wenn abgebrochen oder nicht verfügbar (Android). */
export async function pickFolder(title: string): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ directory: true, multiple: false, title });
    return typeof res === "string" ? res : null;
  } catch {
    return null;
  }
}
