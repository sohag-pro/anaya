# Anaya logo

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="anaya-lockup-on-dark.svg">
    <img src="anaya-lockup.svg" width="320" alt="The Anaya logo: the Peak mark next to the name Anaya">
  </picture>
</p>

The logo is called Peak. It is an open capital A drawn as two strokes, with a dot where the crossbar would be. The A is for Anaya, the roof is the home server it runs on, and the dot is the app's live dot, the one the interface shows while something is working for you.

Peak was chosen on 2026-12-08 from five directions. The [round 1 board](round-1/logo-options.html) shows all five. It is an HTML page, so open it in a browser rather than on GitHub.

## Files

All files are SVG, apart from the two bitmaps in `png/`. Use them as they are.

| File | Use |
|---|---|
| `anaya-mark.svg` | The mark in color, on light backgrounds |
| `anaya-mark-on-dark.svg` | The mark in color, on dark backgrounds |
| `anaya-mark-black.svg`, `anaya-mark-white.svg` | The mark in one color, for print, engraving and photos |
| `anaya-lockup.svg` | Mark and name, on light backgrounds |
| `anaya-lockup-on-dark.svg` | Mark and name, on dark backgrounds |
| `anaya-lockup-black.svg`, `anaya-lockup-white.svg` | Mark and name in one color |
| `anaya-app-icon.svg` | The app icon, light, with its squircle shape and rim light |
| `anaya-app-icon-dark.svg` | The app icon for dark appearance |
| `anaya-app-icon-full.svg` | The light app icon as a full square, for systems that cut their own shape |
| `anaya-favicon.svg` | Browser tabs, and anywhere the logo needs a tile at 32 px or smaller |
| `anaya-construction.svg` | The construction drawing below |
| `anaya-social.svg` | Link preview image, 1280×640 |
| `png/anaya-app-icon-1024.png` | The light app icon at 1024 px, for places that only take bitmaps |
| `png/anaya-social.png` | The link preview as a bitmap, for the GitHub repository settings |

## Construction

<p align="center">
  <img src="anaya-construction.svg" width="420" alt="Construction drawing on a 100-unit grid: two legs meet at a 55 degree apex, the stroke is 13 units, the dot is 14 units across, and a dashed frame marks the clear space">
</p>

| Part | Specification |
|---|---|
| Grid | 100 × 100 units |
| Legs | One open path from (22, 78) up to the apex at (50, 24) and down to (78, 78). Stroke 13, round caps, round join. The angle at the apex is 55°. |
| Dot | 14 units across, centered at (50, 63.5). There is no crossbar. |
| Bounds | 69 × 67 units, from (15.5, 17.5) to (84.5, 84.5). Each mark file's viewBox is exactly these bounds, so the files carry no padding. |

## Clear space and size

Keep a margin of D on every side of the mark, where D is the diameter of the dot: 14 units, about a fifth of the mark's width. Around the lockup, measure D on the mark at the size it appears in the lockup.

Set the mark at least 16 px tall and the lockup at least 80 px wide. For browser tabs, and anywhere else the logo sits in a tile at 32 px or smaller, use `anaya-favicon.svg`. Its glyph fills more of the tile than the app icon's does, so it stays readable at 16 px.

## Color

| Part | On light backgrounds | On dark backgrounds |
|---|---|---|
| Legs | Gradient at 140°: #5E5CE6, #0A84FF at 55%, #40C8E0 | Gradient at 140°: #8C8AFF, #3D9DFF at 55%, #5FDCEF |
| Dot | #30B0C7 | #7CF0E4 |
| Name | #1D1D1F | #FFFFFF |

The light gradient is the design system's `--brand-gradient` ([design system](../design-system.md), section 5.5). The brighter gradient for dark backgrounds is used only in the logo files. The one-color files draw every part in #000000 or #FFFFFF.

## Lockup

The name is set in Inter Display SemiBold with -0.01em tracking and converted to outlines, so the files need no font. The mark is 1.15 times the height of the capitals and is centered on them. The space between the mark and the name is half the cap height.

Use the lockup files instead of placing the mark next to typed text. Type renders differently from one system to the next, and the outlines don't.

## App icon

<p align="center">
  <img src="anaya-app-icon.svg" width="128" alt="Anaya app icon, light">
  &nbsp;&nbsp;
  <img src="anaya-app-icon-dark.svg" width="128" alt="Anaya app icon, dark">
</p>

The icon uses the same Liquid Glass look as the interface. A squircle (a superellipse with n = 5) holds the brand gradient and a soft sheen from the top left. The glyph is lit from the top left, casts a small shadow below, and the edge of the icon catches a thin rim of light. The glyph is the mark at 66% scale, placed 1.2% above center so it looks centered.

The dark icon has a deep indigo background (#262B6E to #0A0D24) and uses the gradient and dot colors of the dark-background mark.

`anaya-app-icon-full.svg` is the light icon without its squircle and rim, for systems that apply their own mask: Home Screen icons, web app manifests and maskable icons. Its glyph stays inside a centered circle 80% of the canvas wide, which is the safe zone for maskable icons.

## In the app

The app uses these files and never redraws the logo. Where the mark has to follow the text color, it comes from one `Logo` component in `@anaya/ui`, which inlines the one-color mark:

```html
<svg viewBox="15.5 17.5 69 67" aria-hidden="true">
  <path d="M22 78 50 24l28 54" fill="none" stroke="currentColor"
        stroke-width="13" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="50" cy="63.5" r="7" fill="currentColor"/>
</svg>
```

The favicon, touch icons and manifest icons are generated from the SVG files at build time.

## What to avoid

- Adding a crossbar, or joining the dot to the legs.
- Moving, resizing or recoloring the dot on its own.
- Rotating, stretching or outlining the mark, or adding shadows and glows to it. The lighting belongs to the app icon.
- Placing the color mark on photos or mid-tone backgrounds. Use a one-color file there.
- Setting the name in another typeface, or typing it next to the mark.
- Using earlier marks, including the placeholder in the round 1 interface mockups.

## Credits

The name is set in Inter Display, copyright The Inter Project Authors, under the [SIL Open Font License 1.1](https://openfontlicense.org). The files contain outlines of the letters, not the font.
