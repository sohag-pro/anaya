# Round 1 mockup content (shared by all options)

Every option shows the **same screen with the same data**: the Overview (today's "Mission Control"), on desktop and on iPhone. Sentence case everywhere. Plain names, no code names. Fictional data only.

Moment: **Monday, 8 December 2026, 8:40 PM** (Asia/Dhaka).

## Navigation

Names are plain (Apple would never ship "DOCKET" or "INTEL"). Desktop sidebar, grouped:

| Group | Item | Badge | Icon |
|---|---|---|---|
| — | Overview (selected) | | `i-overview` |
| — | Inbox | 3 | `i-inbox` |
| — | Assistant | | `i-assistant` |
| Engineering | Missions | 3 | `i-missions` |
| Engineering | Reviews | 1 | `i-reviews` |
| Engineering | Security | 2 | `i-security` |
| Life | Tasks | 4 | `i-tasks` |
| Life | Calendar | | `i-calendar` |
| Life | Notes | | `i-notes` |
| Life | People | | `i-people` |
| Life | Money | | `i-money` |
| Life | Mail | 5 | `i-mail` |
| Home | Power | | `i-power` |
| Home | Internet | | `i-internet` |
| Home | Car | | `i-car` |
| Home | Server | | `i-server` |
| Home | Backups | | `i-backups` |
| (bottom) | Settings | | `i-settings` |

App name: **Anaya** (brand mark `anaya-mark` on a squircle filled with `url(#anaya-grad)` or an equivalent CSS gradient #5E5CE6 → #0A84FF → #40C8E0).

Phone tab bar: Overview, Inbox (3), Missions, Assistant, More.

## Header

- Title: **Good evening**
- Subtitle: **Monday, 8 December**
- Toolbar: search field ("Search"), a "New" button (`i-plus`; creates a mission, review, note or task), notifications not needed.

## Needs you (3 items)

1. **Approve the plan for "Add CSV export to invoices"**
   acme/billing #142. 5 tasks, about 38 agent calls.
   Actions: **Review plan** (primary), **Later**. Icon `i-missions`, purple.
2. **Question about "Rate-limit the public API"**
   "Should anonymous requests be limited per IP or per API key?"
   Action: **Reply**. Icon `i-question`, blue.
3. **Review ready for PR #881 "Checkout redesign"**
   acme/web. 4 findings, 1 high severity.
   Action: **Open review**. Icon `i-reviews`, orange (because of the high finding).

## Missions (3 active)

Stages, in order: Plan → Build → Test → Review → Deliver.

| Mission | Repo | Stage | Detail | Elapsed | Progress | Tint |
|---|---|---|---|---|---|---|
| Rate-limit the public API | acme/api #139 | Building | 3 of 5 tasks merged, 2 agents working | 47 min | 60% | blue, live |
| Fix flaky checkout tests | acme/web #137 | Testing | Running the full test suite | 1 hr 12 min | 85% | teal, live |
| Add CSV export to invoices | acme/billing #142 | Waiting for you | Plan ready | 6 min | 20% | orange |

Only running missions may show a subtle live indicator (one soft pulse on a small dot). Nothing else animates on its own.

## Claude usage

- Current session: **62%**, resets in 1 hr 48 min
- This week, all models: **41%**, resets Thursday 10:00
- This week, Opus: **28%**
- Billing: **Using API credit**, $4.18 today

## Home

| Tile | Primary | Secondary |
|---|---|---|
| Power | On grid | 231 V. Backup battery ready. Last outage Saturday, 14 min |
| Internet | Online | 2 of 2 links up. 94 Mbps down |
| Car | Parked at home | Fuel 62%. Registration renews in 9 days |
| Server | Healthy | Storage 61% used. CPU 18% |
| Backups | 23 min ago | Copied to Google Drive |
| Services | All up | 14 of 14 |

## Today

- Task: **Renew car registration** (due today, shown in red)
- Task: **Pay electricity bill** (tomorrow)
- Task: **Send invoice to Acme** (Wednesday)
- Deadline: **Algorithms, assignment 6**, due Wednesday 11:59 PM (in 2 days)
- Birthday: **Nadia's birthday**, Thursday

## Money (December)

- Spent **৳18,240** of a **৳30,000** budget (61%)
- Food ৳6,120 · Transport ৳3,980 · Bills ৳3,450 · Other ৳4,690 (sums to ৳18,240)
- **2 expenses to review** (parsed from bank SMS)

## Security

- **2 critical vulnerabilities** in acme/web (lodash, next)
- No leaked secrets in 6 pull requests this week

## Recent

- PR #880 merged into acme/api (18 min ago)
- Backup finished (23 min ago)
- Review posted on PR #877 (1 hr ago)
- Power restored after a 14 min outage (Saturday)

## Optional interaction (only if time allows)

Clicking **Review plan** opens a sheet: "Plan for Add CSV export to invoices", 5 tasks:
1. Add an export endpoint for invoices (acme/billing)
2. Stream rows as CSV with a header row
3. Add date range and status filters
4. Add an Export button to the invoices page
5. Tests for large exports and empty results

Footer: estimated 38 agent calls, about 2 hours. Buttons: **Approve and start** (primary), **Ask for changes**, **Cancel**.
