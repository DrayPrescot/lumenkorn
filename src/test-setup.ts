// Vor jeder Testdatei (vite.config.ts → test.setupFiles): Die Tests erwarten die
// deutschen Texte von `t()`. Die Sprache richtet sich sonst nach dem System – auf
// einem deutschen Rechner bestanden die Tests, in der CI (Englisch) nicht.
import { vi } from "vitest";

vi.stubGlobal("navigator", { language: "de-DE", languages: ["de-DE"] });
