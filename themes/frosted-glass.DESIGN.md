---
version: "alpha"
name: Frosted Glass
description: Dark frosted glass — translucent icy panels over a deep aurora gradient, soft highlights, and generous rounding. The dark palette is the hero; the light palette is a pale frosted variant.
colors:
  primary: "#67E8F9"
  surface-1: "rgba(6, 10, 16, 0.88)"
  surface-2: "rgba(13, 22, 34, 0.72)"
  surface-3: "rgba(24, 38, 56, 0.78)"
  ink: "#EAF4FF"
  muted: "#9DB8D2"
  line: "rgba(165, 200, 235, 0.28)"
  accent: "#67E8F9"
  on-accent: "#05222B"
  success: "#5EEAD4"
  success-bg: "rgba(13, 84, 74, 0.55)"
  danger: "#FDA4AF"
  danger-bg: "rgba(127, 29, 29, 0.55)"
  warning: "#FCD34D"
  warning-bg: "rgba(120, 72, 8, 0.55)"
  info: "#93C5FD"
  info-bg: "rgba(30, 58, 138, 0.55)"
  light:
    surface-1: "rgba(240, 247, 252, 0.88)"
    surface-2: "rgba(255, 255, 255, 0.66)"
    surface-3: "rgba(220, 235, 248, 0.78)"
    ink: "#0A1622"
    muted: "#4A647E"
    line: "rgba(90, 130, 170, 0.35)"
    accent: "#0284C7"
    on-accent: "#FFFFFF"
    success: "#047857"
    success-bg: "rgba(209, 250, 229, 0.80)"
    danger: "#BE123C"
    danger-bg: "rgba(255, 228, 230, 0.85)"
    warning: "#B45309"
    warning-bg: "rgba(254, 243, 199, 0.85)"
    info: "#1D4ED8"
    info-bg: "rgba(219, 234, 254, 0.85)"
typography:
  body:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', sans-serif"
    fontSize: 14px
  mono:
    fontFamily: "ui-monospace, 'Cascadia Code', Consolas, monospace"
    fontSize: 13px
  label-caps:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', sans-serif"
    fontSize: 11px
    fontWeight: 600
    letterSpacing: 0.06em
rounded:
  sm: 6px
  md: 12px
  lg: 20px
spacing:
  unit: 4px
motion:
  panel:
    duration: 150ms
    timingFunction: ease-out
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.on-accent}"
    rounded: "{rounded.md}"
    padding: 2px 12px
  button-secondary:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
    padding: 2px 12px
  card:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
  card-elevated:
    backgroundColor: "{colors.surface-3}"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
---

## Overview

**Dark frosted glass.** The interface reads like panes of
translucent ice laid over a deep aurora: surfaces are never fully
opaque, borders are hairline highlights rather than hard rules,
and the background is a slow gradient of midnight blue, teal, and
sky — never a flat fill. Every panel should look like it could
let light through; every text block sits on a slightly denser
pane than the surface beneath it. The light palette keeps the
same translucency over a pale, frosted sky, for bright rooms.

This theme is dark-first: when in doubt, design for the dark
palette and let the light one be the frosted twin.

## Colors

The palette is built from three families: **deep glass** (the
surfaces), **ice** (text and borders), and **status tints**
(glowing, translucent chips rather than flat fills).

- **surface-1 (dark `rgba(6, 10, 16, 0.88)`):** The base pane —
  app background behind panels. Keep it darkest so raised
  surfaces visibly lift.
- **surface-2 (dark `rgba(13, 22, 34, 0.72)`):** Raised panels,
  inputs, code blocks. Translucency lets the aurora breathe
  through.
- **surface-3 (dark `rgba(24, 38, 56, 0.78)`):** Selected rows,
  hovered controls, elevated cards.
- **ink (`#EAF4FF`):** Primary text — pale ice, never pure
  white, so it never glows against the glass.
- **muted (`#9DB8D2`):** Captions, metadata, placeholders.
- **line (`rgba(165, 200, 235, 0.28)`):** Hairline borders and
  dividers — a highlight, not a wall.
- **accent (`#67E8F9`):** Icy cyan. The sole driver for primary
  actions and focus. Its partner `on-accent` (`#05222B`) is a
  deep sea-ink for text on accent fills.
- **success / danger / warning / info:** Status text on
  translucent tinted chips (`*-bg`). Never use a status color
  as a large flat fill.

Status text on its tinted chip keeps at least 4.5:1 contrast in
both palettes.

## Typography

System sans for UI, monospace for code and file paths. Base size
14px. Hierarchy comes from weight and case (uppercase micro
labels) rather than size jumps — frosted glass keeps type small
and legible, like engraving.

- **Body:** system-ui stack, 14px.
- **Code / paths:** ui-monospace / Cascadia Code, one size down
  from body.

## Layout

4px spacing unit. Panels breathe: 12px padding inside cards,
16px between sections. The sidebar and header are panes, not
borders — a 1px `line` highlight separates them from the main
surface, and the aurora gradient shows through both.

## Elevation & Depth

Depth is translucency, not shadow. Raise a surface by making it
more opaque (`surface-2` over `surface-1`) and by increasing
its radius (`md` → `lg`). Shadows are reserved for floating
elements (menus, popovers) and stay soft and cool-toned
(`rgba(2, 12, 24, 0.35)`), never black.

## Shapes

Rounded everywhere: `sm` 6px for chips and small controls, `md`
12px for buttons and cards, `lg` 20px for elevated panels and
dialogs. Square corners read as bare glass shards; the theme
prefers soft, milled edges.

## Motion & Micro-interaction

150ms ease-out for panel and card transitions. Motion is a
subtle settling — glass settling into place — not a bounce. No
spinners with glow; a quiet opacity pulse is enough.

## Voice & Content Strategy

Calm and precise, like weather reporting. Status copy is short
and factual ("Tests not confirmed", "Compacted 4 turns"); the
glass should feel instrument-like, not chatty.

## Components

- **Buttons** → `button-primary` (accent fill), `button-secondary`
  (surface-2 pane) — both `md` radius, 2px vertical / 12px
  horizontal padding.
- **Cards** → `card` (surface-2, `md`), `card-elevated`
  (surface-3, `lg`) for approvals and compaction summaries.
- **Chips** → status text on `*-bg` tint, `sm` radius.

## Do's and Don'ts

- **Do** keep surfaces translucent and let the aurora show
  through; **don't** use flat opaque fills for panels.
- **Do** use hairline `line` borders; **don't** use heavy
  2px borders except on focus rings.
- **Do** reserve `accent` for primary actions and focus;
  **don't** tint every interactive element cyan.
- **Do** keep ink at `#EAF4FF`, never pure white on glass.
