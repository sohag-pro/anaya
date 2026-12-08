---
name: anaya-design
description: Use when creating, changing, reviewing or mocking up any Anaya UI - pages, React components, CSS, design tokens, colors, spacing, corner radius, icons, copy, themes, gallery screens or HTML mockups - including small restyle requests such as "make primary buttons less round" or "make it red".
---

# Anaya design system

## Overview

Anaya has one design system: Liquid Glass, in `packages/ui` (`@anaya/ui`). Every visual value has one home (a token); every piece of UI is a shared component; pages only compose. Rules: `docs/design/design-system.md`. Read the sections named below before changing UI. Reviewing UI? Use the doc's checklist, §12.6.

Violating the letter of these rules is violating the spirit.

## Step 1: check what exists

- **Your task is building `packages/ui` itself** (the owner asked, or an approved plan step): follow doc §6 and §14.
- **Otherwise, if `packages/ui/` does not exist:** tell the owner it must be built first (doc §14, step 1) and ask before starting. Mockup requests count.
- **It lacks a token or component you need:** add it to `packages/ui` (doc §6.6), then use it.
- **It has what you need:** use it.

Nothing visual is created outside `packages/ui`: no stand-in, temporary or mockup-only tokens or component CSS in `docs/`, mockup folders, pages or patterns.

## Step 2: decide where the change goes (doc §12.1, §6.3)

| Need | Do |
|---|---|
| A component already does it | Use it with props |
| Same component, different meaning | New variant: component tokens, slot mapping, gallery entries |
| Something new | New component in `packages/ui` (doc §6.6) |
| A one-off look for one page | Make it a variant, or use the existing look |
| Change a value | Narrowest tier that matches the intent: variant token, then component token, then system token |

## Where values may live (doc §6.1)

- Colors, shadows, gradients: `tokens/ref.css`, `tokens/system.css`, `tokens/themes/` only.
- Spacing, radius, type sizes: the ref scales; add a missing step to `tokens/ref.css`.
- Component token files: token references, plus that component's own dimensions.
- Component stylesheets: own tokens, private `--_` slots, system tokens. No literals, no `--ref-*`.
- Pages and patterns: no `className`, `style` or CSS.

## When the owner names a raw value (doc §12.2)

"Make it #E5484D", "6px corners". The owner's request is their sign-off for that change.

1. Route it through tokens: a new color goes in `tokens/ref.css` and is referenced at the narrowest tier; a size snaps to its scale or adds a step.
2. Check the gates: text 4.5:1, UI parts 3:1, targets 24px (44px on touch), visible focus.
3. Apply every part that passes. For a part that fails, ship the closest passing value and give the owner the measured ratio plus the one line that applies their exact value.
4. Name every other place the edited token reaches.

## Mockups (doc §6.7)

Gallery screens in `packages/ui/gallery/screens/`, built from real components with fictional data. Round-1 HTML is reference only; never copy its CSS. A throwaway static sketch links the built `@anaya/ui` stylesheet.

## Report (required, fill every line)

```
Design system check
- Tokens: <token> in <file> (<tier>) | none
- Components: <added or changed in packages/ui> | none
- Gallery entries: <added or updated> | none needed: <reason>
- Tests: <added or updated> | missing: <reason>
- Gates: contrast <ratios> · targets · focus · light and dark · reduce transparency
- Reach: <every place the change shows up>
- For the owner: <conflicts with the doc or the request> | none
```

## Red flags: stop

| Thought | Reality |
|---|---|
| "No package yet, so a stand-in stylesheet lets the owner review today" | A stand-in is a second design system that drifts. Ask first. |
| "I'll delete the temporary CSS later" | Temporary copies outlive their reason. |
| "A hex in `tokens/components/` is fine, it's a token file" | Colors live only in ref, system and themes. |
| "The owner asked for this exact value, so skip the gates" | Gates still apply. Everything else they asked for, apply. |
| "Demo in ten minutes, keep the diff tiny" | The token route is the small diff. |
| "Copying round 1's CSS is fastest" | Round 1 is a picture, not a source. |
