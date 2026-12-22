<p align="center">
  <img src="docs/design/logo/anaya-app-icon.svg" width="112" height="112" alt="Anaya app icon">
</p>

<h1 align="center">Anaya</h1>

<p align="center">
  A self-hosted command center for one person.
</p>

<p align="center">
  <a href="#status-and-roadmap"><img src="https://img.shields.io/badge/status-design%20stage-F5A524" alt="Status: design stage"></a>
  <a href="https://laravel.com/rust"><img src="https://img.shields.io/badge/Laravel%20Rust-0.2%20beta-FF2D20" alt="Laravel Rust 0.2 beta"></a>
  <a href="https://inertiajs.com"><img src="https://img.shields.io/badge/Inertia-React%20%2B%20TypeScript-9553E9" alt="Inertia with React and TypeScript"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0A84FF" alt="License: MIT"></a>
</p>

<p align="center">
  <a href="#what-it-does">What it does</a>
  &nbsp;·&nbsp;
  <a href="#status-and-roadmap">Roadmap</a>
  &nbsp;·&nbsp;
  <a href="docs/design/design-system.md">Design system</a>
  &nbsp;·&nbsp;
  <a href="docs/design/logo/README.md">Logo</a>
</p>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.png">
  <img src="docs/images/overview-light.png" alt="The Overview screen in the Liquid Glass design, on a desktop window and a phone. A glass sidebar groups the modules under Engineering, Life and Home. Cards show three decisions waiting for you, three running missions with their progress, usage rings, today's tasks and the monthly budget.">
</picture>

<p align="center"><sub>Design mockup of the Overview screen, with fictional data. There is no running app yet.</sub></p>

Anaya puts a crew of AI coding agents to work on your GitHub issues, has specialist agents review your pull requests, and watches your repositories for vulnerable dependencies and leaked secrets. The same app keeps your tasks, notes, contacts and spending, and keeps watch at home: power, internet, the services you run, the home server, backups and the car. It runs on your own server, for one user.

## What it does

Overview shows what needs you today and what is running right now. Inbox collects every decision that is waiting on you, and Assistant is a chat assistant that briefs you and plans your day. The other modules sit in three groups:

| Group | Module | What it does |
|---|---|---|
| Engineering | Missions | AI agents take a GitHub issue from plan to merged pull request in sandboxed containers, and ask you when they need a decision |
| | Reviews | A panel of specialist agents reviews pull requests and posts the review to GitHub |
| | Security | Vulnerability alerts for your dependencies, and scans for leaked secrets |
| Life | Tasks | Tasks, reminders and deadlines |
| | Calendar | Events and deadlines on one calendar |
| | Notes | Notes and documents with keyword and semantic search |
| | People | Contacts, important dates and how often you keep in touch |
| | Money | Expenses and budgets, including spending read from bank SMS |
| | Mail | Incoming mail sorted by rules, with digests |
| Home | Power | Grid outages and how long the backup power lasts |
| | Internet | Router status, connection checks, speed tests and connected devices |
| | Services | Uptime of the services you run |
| | Server | Health of the home server |
| | Backups | Scheduled, encrypted backups and restores |
| | Car | Trips, fuel and document expiry dates |

Anaya also reaches you on WhatsApp, so you can answer it from your phone. All of these modules exist in the first version of Anaya, and the rewrite keeps them under plain names. In the rewrite every module gets an off switch, so a fork can run only the parts it needs.

## Status and roadmap

The rewrite is at the design stage. There is no application yet, and the one thing to run is the design system's component gallery: run `npm install`, then `npm run gallery`. The gallery also hosts the Overview screen from the first mockup round, rebuilt from real components with fictional data: press Overview, below the component names.

The first version is a Laravel PHP app with a Livewire interface. This repository moves it to Laravel Rust with an Inertia single-page front end, renames every module in plain words, and gives it a new interface.

- [x] Scope: what to keep, simplify or drop from the first version
- [x] Interface direction: Liquid Glass, chosen from three mockups
- [x] Design system, first draft
- [x] Logo
- [x] Design system package: tokens, core components and a component gallery
- [x] App shell and the Overview screen
- [ ] A gallery screen for each module
- [ ] The application on Laravel Rust
- [ ] First release

Laravel Rust is in beta (version 0.2 in December 2026), so parts of the plan will move with the framework.

## Stack

| Part | Choice |
|---|---|
| Server | [Laravel Rust](https://laravel.com/rust), on Axum and Tokio |
| Front end | [Inertia](https://inertiajs.com) with React, TypeScript and Vite |
| Interface | `@anaya/ui`, the design system package in this repository |

## Commands

Run these from the repository root.

| Command | What it does |
|---|---|
| `npm install` | Installs the workspace dependencies |
| `npx playwright install chromium` | Installs the browser the tests run in |
| `npm run gallery` | Starts the component gallery |
| `npm test` | Runs the tool tests and the `@anaya/ui` tests, without the screenshot comparisons |
| `npm run size:check -w @anaya/ui` | Builds the package and checks the stylesheet size budget |

## Design

The interface follows the Liquid Glass style Apple introduced with iOS 26 and macOS 26. Navigation floats on clear glass over one soft backdrop, content sits on glass cards, controls are capsule-shaped, and nothing moves unless something is happening. Anaya borrows the style only: it ships no Apple fonts, symbols or logos.

Every visual value, from colors and corner radii to spacing, blur and timing, is a CSS custom property defined in one place, and every piece of the interface is a shared component. Pages arrange components and never style them. Making primary buttons less round is a one-line change to `--button-primary-radius` in `packages/ui/src/tokens/components/button.css`, and every primary button follows.

`@anaya/ui/styles.css` is the built stylesheet, `packages/ui/dist/anaya-ui.css`, which `npm run build -w @anaya/ui` writes next to `dist/sprite.svg`, so a throwaway sketch links those two files and needs no build setup of its own.

The [design system](docs/design/design-system.md) has the rules, the token tiers, the component catalog and the build order. The [logo guidelines](docs/design/logo/README.md) cover the mark, its colors, clear space and files. The first interface mockups are in [docs/design/mockups/round-1/](docs/design/mockups/round-1/). They are HTML pages, so open them in a browser.

## Repository layout

```
.claude/skills/anaya-design/   agent skill for any UI work
docs/design/design-system.md   the design system
docs/design/mockups/round-1/   first interface directions
docs/design/logo/              logo files and guidelines
docs/design/logo/round-1/      first logo directions
docs/images/                   images for this README
packages/ui/                   @anaya/ui, the design system package and its gallery
```

## Working with AI agents

Claude Code picks up the `anaya-design` skill in `.claude/skills/` for any UI task. The skill sends the agent to existing tokens and components first, has it add anything missing to the design system package rather than to a page, and makes it report contrast and target-size checks. Other agents can follow the same rules from the design system doc.

## Contributing

Anaya is not ready for code contributions: there is no application yet, and the design system package is at the start of the build order. Questions and feedback on the design are welcome as issues.

## Security

Please report security problems privately, through **Report a vulnerability** on the repository's Security tab, and not in a public issue.

## License

Anaya is released under the [MIT License](LICENSE).

## Credits

The wordmark is set in [Inter](https://github.com/rsms/inter), which is also the interface font on systems other than Apple's. Inter is copyright The Inter Project Authors and released under the SIL Open Font License 1.1. The visual style follows Apple's Liquid Glass design language. Anaya is an independent project and is not affiliated with or endorsed by Apple.
