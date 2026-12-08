// Hilfen für den Reiter „Licht“: Lampenfarbe zum Anzeigen und die Skalen der
// Regler. Die Farbe im Bild rechnet die Pipeline (relight.rs: `light_color`),
// hier geht es nur um Punkte und Schienen der Oberfläche.

/** Grenzen wie params.rs (`Light`) */
export const KELVIN_MIN = 2000;
export const KELVIN_MAX = 12000;
export const KELVIN_NEUTRAL = 5500;
export const DISTANCE_MIN = -5;
export const DISTANCE_MAX = 10;

/** Glühender schwarzer Körper, angenähert (Tanner Helland), sRGB 0…255 */
function blackbody(k: number): [number, number, number] {
  const t = k / 100;
  const r = t <= 66 ? 255 : 329.698727446 * Math.pow(t - 60, -0.1332047592);
  const g = t <= 66 ? 99.4708025861 * Math.log(t) - 161.1195681661 : 288.1221695283 * Math.pow(t - 60, -0.0755148492);
  const b = t >= 66 ? 255 : t <= 19 ? 0 : 138.5177312231 * Math.log(t - 10) - 305.0447927307;
  return [r, g, b].map((v) => Math.min(255, Math.max(0, v))) as [number, number, number];
}

/** Lampenfarbe als CSS-Farbe; 5500 K (neutral) ist Weiß */
export function lightCss(kelvin: number): string {
  const c = blackbody(Math.min(KELVIN_MAX, Math.max(KELVIN_MIN, kelvin)));
  const n = blackbody(KELVIN_NEUTRAL);
  const rel = c.map((v, i) => v / n[i]);
  const top = Math.max(...rel);
  const [r, g, b] = rel.map((v) => Math.round((v / top) * 255));
  return `rgb(${r} ${g} ${b})`;
}

export type Rgb = [number, number, number];

/** Farbe einer Lampe zum Anzeigen (Punkt in der Liste, Lampe auf dem Bild).
 *  RGB auf den hellsten Kanal gestreckt: Die Helligkeit regelt „Stärke“, und
 *  ein dunkles Rot soll auf dunklem Grund noch als Rot zu sehen sein. */
export function lampCss(l: { kelvin: number; useRgb: boolean; rgb: Rgb }): string {
  if (!l.useRgb) return lightCss(l.kelvin);
  const top = Math.max(...l.rgb);
  if (top <= 0) return "rgb(0 0 0)";
  const [r, g, b] = l.rgb.map((v) => Math.round((Math.min(255, Math.max(0, v)) / top) * 255));
  return `rgb(${r} ${g} ${b})`;
}

/** `#rrggbb` (Kleinbuchstaben) */
export function toHex(rgb: Rgb): string {
  return "#" + rgb.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("");
}

/** `#rrggbb` oder `#rgb`, Raute und Groß-/Kleinschreibung egal; sonst `null` */
export function parseHex(text: string): Rgb | null {
  let s = text.trim().replace(/^#/, "");
  if (/^[0-9a-f]{3}$/i.test(s)) s = [...s].map((c) => c + c).join("");
  if (!/^[0-9a-f]{6}$/i.test(s)) return null;
  return [0, 2, 4].map((i) => parseInt(s.slice(i, i + 2), 16)) as Rgb;
}

/** Schiene eines Kanalreglers: dieser Kanal von 0 bis 255, die anderen wie eingestellt */
export function channelTrack(rgb: Rgb, k: 0 | 1 | 2): string {
  const at = (v: number) => {
    const c = [...rgb];
    c[k] = v;
    return `rgb(${c.map((x) => Math.round(x)).join(" ")})`;
  };
  return `linear-gradient(to right, ${at(0)}, ${at(255)})`;
}

/** Farbfolien zum schnellen Wählen: Weiß, Rot, Orange, Gelb, Grün, Cyan,
 *  Blau, Lila, Magenta (Namen in `LightPanel`) */
export const GEL_COLORS: Rgb[] = [
  [255, 255, 255],
  [255, 40, 30],
  [255, 130, 20],
  [255, 220, 40],
  [60, 230, 70],
  [30, 210, 255],
  [40, 90, 255],
  [150, 70, 255],
  [255, 50, 200],
];

/** Kelvin-Regler gleichmäßig in Mired (gleiche Wege, gleich starke Farbänderung) */
export const MIRED_SCALE = {
  to: (k: number) => (1e6 / KELVIN_MIN - 1e6 / k) / (1e6 / KELVIN_MIN - 1e6 / KELVIN_MAX),
  from: (p: number) => 1e6 / (1e6 / KELVIN_MIN - p * (1e6 / KELVIN_MIN - 1e6 / KELVIN_MAX)),
};

// Abstand: Wurzelskala mit Vorzeichen – nahe am Ziel ändert sich viel, daher
// bekommt der Bereich um 0 mehr Weg als die letzten Meter
const root = (v: number) => Math.sign(v) * Math.sqrt(Math.abs(v));
const R_MIN = root(DISTANCE_MIN);
const R_MAX = root(DISTANCE_MAX);
export const DISTANCE_SCALE = {
  to: (v: number) => (root(v) - R_MIN) / (R_MAX - R_MIN),
  from: (p: number) => {
    const r = R_MIN + p * (R_MAX - R_MIN);
    return Math.sign(r) * r * r;
  },
};
