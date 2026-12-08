// Histogramm eines gerenderten Bildes, im Browser auf einer verkleinerten
// Kopie berechnet – für die Form reicht das völlig.

/** RGB-Parade: gezählt wird in voller Auflösung (Spalten je Kanal über die
 *  Bildbreite, Helligkeitsstufen), gezeichnet in der Größe der Anzeige */
export const PARADE_COLS = 256;
export const PARADE_LEVELS = 256;

export interface Bins {
  /** Rot, Grün, Blau, Helligkeit (Rec. 709) je 256 Stufen */
  bins: [Uint32Array, Uint32Array, Uint32Array, Uint32Array];
  /** Anteil der Pixel nahe Schwarz bzw. Weiß (abgeschnitten) */
  clipLow: number;
  clipHigh: number;
  /** RGB-Parade, nur wenn verlangt (kostet etwa so viel wie das Histogramm) */
  parade: Parade | null;
}

export interface Parade {
  /** Je Kanal PARADE_LEVELS Zeilen (dunkel → hell) × PARADE_COLS Spalten
   *  (links → rechts im Bild), Zähler hintereinander */
  counts: Uint32Array;
  /** Pixel je Spalte */
  column: Uint32Array;
}

/** Letzte Anfrage: Histogramm und Kurvenfeld fragen dieselbe URL, einmal rechnen. */
let last: { src: string; parade: boolean; promise: Promise<Bins> } | null = null;
/** Ein Zeichenfläche für alle Berechnungen */
let scratch: HTMLCanvasElement | null = null;

/** Lädt das Bild `src` und zählt die Stufen (je URL nur einmal); mit
 *  `parade` auch für die RGB-Parade. */
export function loadBins(src: string, parade = false): Promise<Bins> {
  if (last?.src === src && (last.parade || !parade)) return last.promise;
  const promise = compute(src, parade);
  const entry = { src, parade, promise };
  last = entry;
  // Fehlschläge (z. B. bereits widerrufene Objekt-URL) nicht zwischenspeichern
  promise.catch(() => {
    if (last === entry) last = null;
  });
  return promise;
}

/** Bild laden – über `<img>`, nicht `fetch`: Die CSP der App erlaubt `blob:`
 *  nur als Bildquelle (`img-src`), nicht für `connect-src`. */
function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const el = new Image();
    el.onload = () => resolve(el);
    el.onerror = () => reject(new Error("Bild nicht lesbar"));
    el.src = src;
  });
}

/** Pixel des Bildes in voller Größe (RGBA) */
async function readPixels(src: string): Promise<{ w: number; h: number; px: Uint8ClampedArray }> {
  const el = await loadImage(src);
  const w = el.naturalWidth;
  const h = el.naturalHeight;
  scratch ??= document.createElement("canvas");
  scratch.width = w;
  scratch.height = h;
  const ctx = scratch.getContext("2d", { willReadFrequently: true })!;
  ctx.drawImage(el, 0, 0);
  return { w, h, px: ctx.getImageData(0, 0, w, h).data };
}

/** Schwellen für „abgeschnitten“ (Prozentangaben unter dem Histogramm) */
const CLIP_HIGH = 254;
const CLIP_LOW = 1;

/** Ganzes Vorschaubild: Auch kleine Spitzlichter zählen, die eine verkleinerte
 *  Kopie wegmitteln würde. */
async function compute(src: string, parade: boolean): Promise<Bins> {
  const { w, h, px } = await readPixels(src);
  return countPixels(px, w, h, parade);
}

/** Zählt die Stufen eines RGBA-Bildes w×h, mit `parade` in demselben
 *  Durchgang auch je Spalte für die RGB-Parade. */
export function countPixels(px: Uint8ClampedArray, w: number, h: number, parade = false): Bins {
  const bins: Bins["bins"] = [new Uint32Array(256), new Uint32Array(256), new Uint32Array(256), new Uint32Array(256)];
  // Parade: Zähler, Pixel je Spalte, Spalte je Bild-x
  const lane = PARADE_LEVELS * PARADE_COLS;
  const counts = parade ? new Uint32Array(3 * lane) : null;
  const column = new Uint32Array(parade ? PARADE_COLS : 0);
  const colOf = new Uint16Array(parade ? w : 0);
  for (let x = 0; x < colOf.length; x++) colOf[x] = Math.min(PARADE_COLS - 1, Math.floor((x * PARADE_COLS) / w));
  // 256 Stufen → PARADE_LEVELS Zeilen
  const shift = Math.round(Math.log2(256 / PARADE_LEVELS));
  let lo = 0;
  let hi = 0;
  // Ausgeschrieben statt über eine Hilfsfunktion: Das läuft bei jedem
  // Vorschaubild, ohne Parade so schnell wie vor ihrer Einführung
  if (!counts) {
    for (let i = 0, end = Math.min(px.length, w * h * 4); i < end; i += 4) {
      const r = px[i];
      const g = px[i + 1];
      const b = px[i + 2];
      bins[0][r]++;
      bins[1][g]++;
      bins[2][b]++;
      bins[3][Math.min(255, (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.5) | 0)]++;
      const m = r > g ? (r > b ? r : b) : g > b ? g : b;
      if (m >= CLIP_HIGH) hi++;
      else if (m <= CLIP_LOW) lo++;
    }
  } else {
    for (let y = 0, i = 0; y < h; y++) {
      for (let x = 0; x < w; x++, i += 4) {
        const r = px[i];
        const g = px[i + 1];
        const b = px[i + 2];
        bins[0][r]++;
        bins[1][g]++;
        bins[2][b]++;
        bins[3][Math.min(255, (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.5) | 0)]++;
        const m = r > g ? (r > b ? r : b) : g > b ? g : b;
        if (m >= CLIP_HIGH) hi++;
        else if (m <= CLIP_LOW) lo++;
        const c = colOf[x];
        counts[(r >> shift) * PARADE_COLS + c]++;
        counts[lane + (g >> shift) * PARADE_COLS + c]++;
        counts[2 * lane + (b >> shift) * PARADE_COLS + c]++;
        column[c]++;
      }
    }
  }
  const p = counts ? { counts, column } : null;
  const n = Math.max(1, w * h);
  return { bins, clipLow: lo / n, clipHigh: hi / n, parade: p };
}

/** Farben der drei Spuren */
const PARADE_COLORS = [
  [235, 85, 75],
  [90, 205, 105],
  [85, 140, 245],
];
/** Hilfslinien bei 0, 25, 50, 75 und 100 % (Deckkraft) */
const GRID_ALPHA = 26;

/** Aufteilung der Zeichenfläche (Pixel) für die Parade */
export interface ParadeLayout {
  /** Spalten je Spur */
  cols: number;
  /** Zeilen (Helligkeitsstufen) */
  levels: number;
  /** Abstand zwischen den Spuren */
  gap: number;
}

/** Parade für eine Anzeige von `w`×`h` Pixeln: so fein wie die Anzeige,
 *  höchstens so fein wie gezählt. */
export function paradeLayout(w: number, h: number): ParadeLayout {
  const gap = Math.max(2, Math.round(w / 100));
  const cols = Math.max(8, Math.min(PARADE_COLS, Math.floor((w - 2 * gap) / 3)));
  const levels = Math.max(16, Math.min(PARADE_LEVELS, Math.round(h)));
  return { cols, levels, gap };
}

/** RGB-Parade als RGBA-Bild: drei Spuren nebeneinander (Rot, Grün, Blau),
 *  je Spalte ein Ausschnitt des Bildes von links nach rechts, unten dunkel,
 *  oben hell. Je dichter eine Stufe belegt ist, desto heller die Spur. */
export function paradeRgba(
  p: Parade,
  { cols, levels, gap }: ParadeLayout,
): { width: number; height: number; data: Uint8ClampedArray<ArrayBuffer> } {
  const width = 3 * cols + 2 * gap;
  const height = levels;
  const data = new Uint8ClampedArray(width * height * 4);
  const lane = PARADE_LEVELS * PARADE_COLS;
  // Gezählte Spalten und Stufen auf die Anzeige zusammenfassen
  const colOf = Uint16Array.from({ length: PARADE_COLS }, (_, i) => Math.floor((i * cols) / PARADE_COLS));
  const lvlOf = Uint16Array.from({ length: PARADE_LEVELS }, (_, i) => Math.floor((i * levels) / PARADE_LEVELS));
  const column = new Float64Array(cols);
  for (let i = 0; i < PARADE_COLS; i++) column[colOf[i]] += p.column[i];
  const counts = new Float64Array(3 * levels * cols);
  for (let c = 0; c < 3; c++) {
    for (let l = 0; l < PARADE_LEVELS; l++) {
      const src = c * lane + l * PARADE_COLS;
      const dst = (c * levels + lvlOf[l]) * cols;
      for (let i = 0; i < PARADE_COLS; i++) counts[dst + colOf[i]] += p.counts[src + i];
    }
  }
  const gridRows = new Set([0, 0.25, 0.5, 0.75, 1].map((f) => Math.round((1 - f) * (height - 1))));
  for (let c = 0; c < 3; c++) {
    const [cr, cg, cb] = PARADE_COLORS[c];
    const x0 = c * (cols + gap);
    for (let row = 0; row < height; row++) {
      const level = levels - 1 - row;
      const grid = gridRows.has(row);
      for (let col = 0; col < cols; col++) {
        const o = (row * width + x0 + col) * 4;
        const total = column[col];
        // Dichte relativ zu gleichmäßig verteilten Stufen (1 = gleichmäßig);
        // Wurzel, damit auch wenige Pixel sichtbar bleiben
        const d = total ? (counts[(c * levels + level) * cols + col] / total) * levels : 0;
        const v = Math.min(1, Math.sqrt(d) * 0.5);
        if (v <= 0) {
          if (grid) data.set([255, 255, 255, GRID_ALPHA], o);
          continue;
        }
        // Dichte Stellen leuchten zum Weiß hin
        const hot = Math.max(0, (v - 0.7) / 0.3) * 0.6;
        data[o] = cr + (255 - cr) * hot;
        data[o + 1] = cg + (255 - cg) * hot;
        data[o + 2] = cb + (255 - cb) * hot;
        data[o + 3] = Math.max(grid ? GRID_ALPHA : 0, 40 + 215 * v);
      }
    }
  }
  return { width, height, data };
}

/** Höchster Wert ohne die Ränder (Ausgebranntes drückt die Skala sonst platt). */
export function peakOf(...bins: Uint32Array[]): number {
  let peak = 1;
  for (const b of bins) for (let i = 2; i < 254; i++) peak = Math.max(peak, b[i]);
  return peak;
}
