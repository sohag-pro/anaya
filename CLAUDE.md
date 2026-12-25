# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project state

Anaya is a self-hosted command center for one person. This repository rewrites the first version, a Laravel PHP app with a Livewire interface, on Laravel Rust with an Inertia single-page front end in React and TypeScript.

Steps 1 and 2 of the build order (§14) are built: `packages/ui` (`@anaya/ui`) holds the tokens, the components, the shell chrome and a component gallery with the Overview screen. On 2026-12-25 the owner merged step 2, skipped a standalone step 3 and started step 4: the Laravel Rust app now lives at the repository root (`Cargo.toml`, `src/`, `database/`, `resources/`), and features are ported from the PHP app one at a time, foundation first, following the audit's keep and simplify verdicts. Each feature adds the `@anaya/ui` components and gallery entries it needs. The repository also holds the design system doc, an agent skill, HTML mockups, the logo and README screenshots.

The owner approved the design doc, including every call in §15.2, on 2026-12-08. Follow the build order in §14: the design system package and its gallery come first (steps 1 to 3) as a standalone npm workspace with no backend. The Laravel Rust app is scaffolded at step 4. Implementation plans live in `docs/superpowers/plans/`.

## Commands

Run every command from the repository root.

- `docker compose up -d`: starts Postgres (port 54320) and Redis (port 63791) for development.
- `cp .env.example .env && cargo run -- key:generate && cargo run -- migrate`: first-time app setup. Load Rust with `source ~/.cargo/env` if `cargo` is missing.
- `npm run dev`: runs the Rust server, the queue worker and Vite together. The app is at http://localhost:8000.
- `cargo test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: the Rust checks.
- `npm run build`: builds the app's front end into `public/build`.
- `npm install`: installs the workspace dependencies.
- `npx playwright install chromium`: installs the browser the component tests run in.
- `npm run gallery`: starts the component gallery in the Vite dev server.
- `npm test`: runs the tool tests, the app's front-end unit tests (`npm run test:app`, `node --test` on `resources/js/**/*.test.ts`) and the `@anaya/ui` tests. It skips the screenshot comparisons.
- `npm run test:visual`: compares screenshots in the Playwright Docker image. Add `-- -u` to rewrite the baselines after a UI change.
- `npm run lint`: runs Stylelint on the CSS and Oxlint on the TypeScript.
- `npm run typecheck`: type-checks `@anaya/ui` and the app's front end.
- `npm run icons -w @anaya/ui`: rebuilds the icon set.
- `npm run icons:check`: checks that the icon set is up to date.

CI runs the checks, the tests and `npm run build -w @anaya/ui` on every pull request and every push to `main`.

## Where things are

- `src/`, `database/migrations/`, `tests/`: the Laravel Rust app. Load the matching skill in `.agents/skills/` before touching an area, and read the installed framework docs it points to; never guess an API from Laravel PHP.
- `resources/js/`: the app's pages (`pages/`), the shell (`layouts/AppLayout.tsx`) and the module registry (`domain/modules.ts`).
- `docs/audit/features/`: private, git-ignored notes on every feature of the PHP app, one file per module. Read the module's file before porting it.

- `docs/design/design-system.md`: the source of truth for every UI rule. Token tiers §6.1, worked example §6.2, component catalog §7, module registry §8.2, quality gates §11, review checklist §12.6, build order §14, decisions §15.
- `.claude/skills/anaya-design/SKILL.md`: the project skill for any UI task, mockups included. Use it; it points back to the design doc.
- `docs/design/logo/`: logo files and their guidelines in `README.md`. Use the files and never redraw the logo.
- `docs/design/mockups/round-1/`: the first three interface directions as static HTML. Option B, Liquid Glass, was chosen. These are reference pictures: never copy their CSS into the app.
- `docs/images/`: README screenshots, captured from `option-b-glass.html` with headless Chrome.
- `docs/audit/`: a private audit of the PHP app, ignored by git. Never commit it or copy its personal details into tracked files.

## Architecture

This comes from the design doc, which the owner approved.

- `packages/ui` (`@anaya/ui`) is a workspace package that holds every design token and component. Pages and patterns only compose components: no CSS, `className` or `style` in them.
- Tokens come in tiers: ref (raw values), then system (meaning), then component, then private `--_` slots inside a component's stylesheet. Colors, shadows and gradients live only in `tokens/ref.css`, `tokens/system.css` and `tokens/themes/`. Every value changes in one place: primary button radius, for example, is `--button-primary-radius` in `packages/ui/src/tokens/components/button.css`.
- React Aria Components is the behavior layer. `@anaya/ui` never imports Inertia; the app connects React Aria's `RouterProvider` to Inertia's router once, at the root.
- One module registry, `resources/js/domain/modules.ts`, holds each module's UI name, icon, hue, sidebar group, route, badge source and enabled flag. The sidebar, tab bar, command palette and Settings all read it.
- State colors come from `resources/js/domain/tones.ts`. Currency, dates, durations and percentages go through `resources/js/lib/format.ts`.
- Domain compositions such as `NeedsYouCard` live in `resources/js/patterns/` and use only `@anaya/ui` components.
- The Laravel Rust starter ships Tailwind. The design doc removes it (§4.2).

## Laravel Rust

Laravel Rust is in beta (0.2.0 in December 2026) and changes fast, and its Inertia adapter is in alpha. Check the current docs before relying on an API: https://laravel.com/rust/docs, with each page also available as Markdown at `https://laravel.com/rust/docs/0.x/<slug>.md`. The CLI is `laravel` and replaces artisan; `laravel new <name> --rust` creates an app.

## Rules

- Always make small commits: one logical change per commit, in Conventional Commits style (`docs: ...`, `fix(mockups): ...`).
- The interface uses plain module names, never the PHP app's code names. The mapping is in design doc §5.12.
- Anaya is open source. Keep personal hosts, names, emails and real data out of the repository; mockups and screenshots use fictional data.
- Borrow Apple's style only. Never ship Apple fonts, SF Symbols, logos or other Apple assets.
- Docs use plain sentences and sentence-case headings, with no em dashes.
