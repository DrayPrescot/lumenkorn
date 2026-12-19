// Typen, Standardwerte und reine Hilfen der Backend-Schnittstelle
// (spiegeln lumenkorn-core/src/model.rs und lumenkorn-develop/src/params.rs).
// Ausgelagert aus api.ts, damit api.ts und mock.ts sich nicht zirkulär importieren.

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
  rating?: number;
  flag?: number;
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
  limit?: number | null;
  offset?: number | null;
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
  colorGrade: {
    shadows: { ...NEUTRAL_WHEEL },
    midtones: { ...NEUTRAL_WHEEL },
    highlights: { ...NEUTRAL_WHEEL },
    global: { ...NEUTRAL_WHEEL },
    blending: 50,
    balance: 0,
  },
  toneCurve: { rgb: [], red: [], green: [], blue: [], preserveColors: true },
  monochrome: false,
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
export type AiQuality = "standard" | "pro";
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
  /** Zentrale Modellqualität: Standard (IS-Net, SFace, CLIP) oder Pro (BiRefNet Lite, AuraFace-v1, SigLIP 2) */
  quality: AiQuality;
  /** BioCLIP-Wörterbuchstufe (1 = Standard, 2 = Erweitert, 3 = Vollständig) */
  bioclipTier: number;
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
  backend: "webgpu";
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
  masksProReady: boolean;
  masksProDownloadSize: number;
  facesProReady: boolean;
  facesProDownloadSize: number;
  clipProReady: boolean;
  clipProDownloadSize: number;
  animalsTier2Ready: boolean;
  animalsTier2DownloadSize: number;
  animalsTier3Ready: boolean;
  animalsTier3DownloadSize: number;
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

export type AiComponent = "clip" | "clipPro" | "masks" | "denoise" | "faces" | "repair" | "animals" | "animalsTier2" | "animalsTier3" | "upscale" | "relight" | "masksPro" | "facesPro" | "webgpu";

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

