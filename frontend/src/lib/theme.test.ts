import { describe, expect, it, vi } from "vitest";
import type { Theme } from "./api";
import { applyTheme, resolvePalette } from "./theme";

const theme: Theme = {
  id: "test",
  name: "Test",
  version: "1.0.0",
  description: "",
  colors: {
    light: { ink: "#111111", "surface-1": "#ffffff" },
    dark: { ink: "#eeeeee", "surface-1": "#000000" },
  },
  typography: { "font-family": "TestFont, sans-serif" },
  spacing: { unit: "6px" },
  radius: { md: "10px" },
  components: {},
};

describe("theme application", () => {
  it("resolves light vs dark by mode", () => {
    expect(resolvePalette(theme, "light", true).ink).toBe("#111111");
    expect(resolvePalette(theme, "dark", false).ink).toBe("#eeeeee");
    expect(resolvePalette(theme, "system", true).ink).toBe("#eeeeee");
    expect(resolvePalette(theme, "system", false).ink).toBe("#111111");
  });

  it("follows OS changes while system mode is active", () => {
    const original = window.matchMedia;
    let listener: (() => void) | undefined;
    const mediaState = { matches: false };
    const media = {
      get matches() { return mediaState.matches; },
      addEventListener: (_type: string, callback: () => void) => { listener = callback; },
      removeEventListener: vi.fn(),
    } as unknown as MediaQueryList;
    Object.defineProperty(window, "matchMedia", { configurable: true, value: vi.fn(() => media) });
    try {
      applyTheme(theme, "system");
      expect(document.documentElement.dataset.effectiveThemeMode).toBe("light");
      mediaState.matches = true;
      listener?.();
      expect(document.documentElement.dataset.effectiveThemeMode).toBe("dark");
    } finally {
      applyTheme(theme, "light");
      Object.defineProperty(window, "matchMedia", { configurable: true, value: original });
    }
  });

  it("sets CSS custom properties and data attributes", () => {
    applyTheme(theme, "dark");
    expect(document.documentElement.style.getPropertyValue("--theme-ink")).toBe("#eeeeee");
    expect(document.documentElement.style.getPropertyValue("--theme-surface-1")).toBe("#000000");
    expect(document.documentElement.dataset.theme).toBe("test");
    expect(document.documentElement.dataset.themeMode).toBe("dark");
    expect(document.documentElement.dataset.effectiveThemeMode).toBe("dark");
    expect(document.documentElement.style.colorScheme).toBe("dark");
  });
});
