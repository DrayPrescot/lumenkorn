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
