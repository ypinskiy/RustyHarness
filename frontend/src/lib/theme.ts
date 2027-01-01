import type { Theme } from "./api";

/** Resolve the effective palette for a theme + mode. */
export function resolvePalette(
  theme: Theme,
  mode: string,
  prefersDark: boolean,
): Record<string, string> {
  const isDark = mode === "dark" || (mode === "system" && prefersDark);
  return isDark ? theme.colors.dark : theme.colors.light;
}

let activeTheme: Theme | null = null;
let activeMode = "system";
let systemQuery: MediaQueryList | null = null;

function prefersDark(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function onSystemThemeChange(): void {
  if (activeTheme && activeMode === "system") applyTheme(activeTheme, activeMode);
}

function syncSystemListener(mode: string): void {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
  if (mode === "system") {
    if (systemQuery) return;
    systemQuery = window.matchMedia("(prefers-color-scheme: dark)");
    if (typeof systemQuery.addEventListener === "function") {
      systemQuery.addEventListener("change", onSystemThemeChange);
    } else {
      systemQuery.addListener(onSystemThemeChange);
    }
  } else if (systemQuery) {
    if (typeof systemQuery.removeEventListener === "function") {
      systemQuery.removeEventListener("change", onSystemThemeChange);
    } else {
      systemQuery.removeListener(onSystemThemeChange);
    }
    systemQuery = null;
  }
}

/** Apply a theme and keep system-mode palettes in sync with the OS. */
export function applyTheme(theme: Theme, mode: string): void {
  if (typeof document === "undefined") return;
  activeTheme = theme;
  activeMode = mode;
  const dark = mode === "dark" || (mode === "system" && prefersDark());
  const palette = dark ? theme.colors.dark : theme.colors.light;
  const root = document.documentElement;
  for (const [token, value] of Object.entries(palette)) {
    root.style.setProperty(`--theme-${token}`, value);
  }
  const fontFamily = theme.typography?.["font-family"];
  if (fontFamily) root.style.setProperty("--theme-font-family", fontFamily);
  const unit = theme.spacing?.unit;
  if (unit) root.style.setProperty("--spacing", unit);
  for (const [size, value] of Object.entries(theme.radius ?? {})) {
    root.style.setProperty(`--radius-${size}`, value);
  }
  root.style.colorScheme = dark ? "dark" : "light";
  root.dataset.theme = theme.id;
  root.dataset.themeMode = mode;
  root.dataset.effectiveThemeMode = dark ? "dark" : "light";
  // Page background for themes with translucent surfaces; cleared for
  // opaque themes.
  document.body.style.background = theme.background?.[dark ? "dark" : "light"] ?? "";
  syncSystemListener(mode);
}
