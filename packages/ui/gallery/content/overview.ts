// Round-1 `_shared/content.md`: Monday, 8 December 2026, 8:40 PM (Asia/Dhaka). Fictional data.
import type { IconName, SymbolHue, Tone } from '@anaya/ui';

export interface NeedsYouItem {
  id: string;
  title: string;
  detail: string;
  icon: IconName;
  hue: SymbolHue;
  actions: { primary: string; secondary?: string };
  href: string;
  /** The mission a plan belongs to, for the plan sheet's title. */
  subject?: string;
  /** What the plan is expected to cost. */
  estimate?: string;
}
export interface Mission {
  id: string;
  title: string;
  repo: string;
  stage: 'Building' | 'Testing' | 'Waiting for you' | 'Delivered';
  detail: string;
  elapsed: string;
  /** Percent, 0 to 100. */
  progress: number;
  hue: SymbolHue;
  live: boolean;
}
export interface UsageSession {
  current: { value: number; resetsIn: string };
  week: { value: number; resetsAt: string };
  weekOpus: { value: number };
  billing: string;
}
export interface HomeTileRow {
  id: string;
  icon: IconName;
  hue: SymbolHue;
  label: string;
  value: string;
  detail: string;
}
export interface BudgetMonth {
  spent: number;
  budget: number;
  currency: string;
  segments: { label: string; value: number; hue: SymbolHue }[];
  reviewCount: number;
}
export interface TodayItem {
  id: string;
  title: string;
  when: 'today' | 'tomorrow' | (string & {});
  tone?: Tone;
  /** An item that cannot be ticked off shows a symbol of this icon and `hue` instead of a check circle. */
  icon?: IconName;
  hue?: SymbolHue;
}
export interface ActivityItem {
  id: string;
  title: string;
  when: string;
  icon: IconName;
  hue: SymbolHue;
}
export interface PlanTask {
  id: string;
  title: string;
  repo: string;
}

export const brand = 'Anaya';
export const overviewHeader = { title: 'Good evening', subtitle: 'Monday, 8 December' };

export const needsYouItems: NeedsYouItem[] = [
  {
    id: 'plan-142',
    title: 'Approve the plan for "Add CSV export to invoices"',
    detail: 'acme/billing #142. 5 tasks, about 38 agent calls.',
    icon: 'missions',
    hue: 'purple',
    actions: { primary: 'Review plan', secondary: 'Later' },
    href: '/missions/142',
    subject: 'Add CSV export to invoices',
    estimate: 'Estimated 38 agent calls, about 2 hours.',
  },
  {
    id: 'question-139',
    title: 'Question about "Rate-limit the public API"',
    detail: '"Should anonymous requests be limited per IP or per API key?"',
    icon: 'question',
    hue: 'blue',
    actions: { primary: 'Reply' },
    href: '/missions/139',
  },
  {
    id: 'review-881',
    title: 'Review ready for PR #881 "Checkout redesign"',
    detail: 'acme/web. 4 findings, 1 high severity.',
    icon: 'reviews',
    hue: 'orange',
    actions: { primary: 'Open review' },
    href: '/reviews/881',
  },
];

export const missions: Mission[] = [
  { id: '139', title: 'Rate-limit the public API', repo: 'acme/api #139', stage: 'Building', detail: '3 of 5 tasks merged, 2 agents working', elapsed: '47 min', progress: 60, hue: 'blue', live: true },
  { id: '137', title: 'Fix flaky checkout tests', repo: 'acme/web #137', stage: 'Testing', detail: 'Running the full test suite', elapsed: '1 hr 12 min', progress: 85, hue: 'teal', live: true },
  { id: '142', title: 'Add CSV export to invoices', repo: 'acme/billing #142', stage: 'Waiting for you', detail: 'Plan ready', elapsed: '6 min', progress: 20, hue: 'orange', live: false },
];

export const usageSession: UsageSession = {
  current: { value: 62, resetsIn: '1 hr 48 min' },
  week: { value: 41, resetsAt: 'Thursday 10:00' },
  weekOpus: { value: 28 },
  billing: 'Using API credit, $4.18 today',
};

export const homeTileRows: HomeTileRow[] = [
  { id: 'power', icon: 'power', hue: 'yellow', label: 'Power', value: 'On grid', detail: '231 V. Backup battery ready. Last outage Saturday, 14 min' },
  { id: 'internet', icon: 'internet', hue: 'blue', label: 'Internet', value: 'Online', detail: '2 of 2 links up. 94 Mbps down' },
  { id: 'car', icon: 'car', hue: 'orange', label: 'Car', value: 'Parked at home', detail: 'Fuel 62%. Registration renews in 9 days' },
  { id: 'server', icon: 'server', hue: 'indigo', label: 'Server', value: 'Healthy', detail: 'Storage 61% used. CPU 18%' },
  { id: 'backups', icon: 'backups', hue: 'green', label: 'Backups', value: '23 min ago', detail: 'Copied to Google Drive' },
  { id: 'services', icon: 'services', hue: 'teal', label: 'Services', value: 'All up', detail: '14 of 14' },
];

export const budgetMonth: BudgetMonth = {
  spent: 18240,
  budget: 30000,
  currency: '৳',
  segments: [
    { label: 'Food', value: 6120, hue: 'orange' },
    { label: 'Transport', value: 3980, hue: 'blue' },
    { label: 'Bills', value: 3450, hue: 'purple' },
    { label: 'Other', value: 4690, hue: 'gray' },
  ],
  reviewCount: 2,
};

export const todayItems: TodayItem[] = [
  { id: 'car-registration', title: 'Renew car registration', when: 'Today', tone: 'critical' },
  { id: 'electricity', title: 'Pay electricity bill', when: 'Tomorrow' },
  { id: 'acme-invoice', title: 'Send invoice to Acme', when: 'Wednesday' },
  { id: 'assignment-6', title: 'Algorithms, assignment 6', when: 'Wednesday 11:59 PM' },
  { id: 'nadia-birthday', title: "Nadia's birthday", when: 'Thursday', icon: 'gift', hue: 'pink' },
];

export const activityItems: ActivityItem[] = [
  { id: 'pr-880', title: 'PR #880 merged into acme/api', when: '18 min ago', icon: 'branch', hue: 'purple' },
  { id: 'backup', title: 'Backup finished', when: '23 min ago', icon: 'backups', hue: 'green' },
  { id: 'pr-877', title: 'Review posted on PR #877', when: '1 hr ago', icon: 'reviews', hue: 'orange' },
  { id: 'power', title: 'Power restored after a 14 min outage', when: 'Saturday', icon: 'power', hue: 'yellow' },
];

export const planTasks: PlanTask[] = [
  { id: 'endpoint', title: 'Add an export endpoint for invoices', repo: 'acme/billing' },
  { id: 'stream', title: 'Stream rows as CSV with a header row', repo: 'acme/billing' },
  { id: 'filters', title: 'Add date range and status filters', repo: 'acme/billing' },
  { id: 'button', title: 'Add an Export button to the invoices page', repo: 'acme/billing' },
  { id: 'tests', title: 'Tests for large exports and empty results', repo: 'acme/billing' },
];

export interface SecurityNote {
  id: string;
  title: string;
  detail?: string;
  icon: IconName;
  hue: SymbolHue;
}

export const securityNotes: SecurityNote[] = [
  { id: 'vulnerabilities', title: '2 critical vulnerabilities in acme/web', detail: 'lodash, next', icon: 'warning', hue: 'red' },
  { id: 'secrets', title: 'No leaked secrets in 6 pull requests this week', icon: 'check-circle', hue: 'green' },
];
