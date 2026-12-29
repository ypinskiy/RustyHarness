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

/** Apply a theme: set CSS custom properties consumed by the
 * semantic Tailwind tokens in index.css. */
export function applyTheme(theme: Theme, mode: string): void {
  if (typeof document === "undefined") return;
  const palette = resolvePalette(
    theme,
    mode,
    typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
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
  // Page background for themes with translucent surfaces
  // (e.g. frosted glass); cleared for opaque themes.
  const background = theme.background?.[isDarkPalette(mode) ? "dark" : "light"];
  document.body.style.background = background ?? "";
  root.dataset.theme = theme.id;
  root.dataset.themeMode = mode;
}

function isDarkPalette(mode: string): boolean {
  return (
    mode === "dark" ||
    (mode === "system" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches)
  );
}
