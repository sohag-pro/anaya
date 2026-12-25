import type { SymbolHue, Tone } from '@anaya/ui';
import { formatPercent } from '../lib/format.ts';

export type Severity = 'critical' | 'high' | 'medium' | 'low' | 'unknown';
export type AlertStatus = 'open' | 'acknowledged' | 'dismissed' | 'fixed';
export type Scope = 'runtime' | 'dev' | 'ci' | 'unknown';
export type Coverage = 'github' | 'disabled' | 'no_permission' | 'token_unscoped';

/** Most severe first. Unknown sits last on screen but pages like high. */
export const severities: Severity[] = ['critical', 'high', 'medium', 'low', 'unknown'];
export const statuses: AlertStatus[] = ['open', 'acknowledged', 'dismissed', 'fixed'];
export const scopes: Scope[] = ['runtime', 'ci', 'dev', 'unknown'];

export const severityLabel: Record<Severity, string> = {
  critical: 'Critical',
  high: 'High',
  medium: 'Medium',
  low: 'Low',
  unknown: 'Unrated',
};

export const severityTone: Record<Severity, Tone> = {
  critical: 'critical',
  high: 'critical',
  medium: 'warning',
  low: 'neutral',
  unknown: 'warning',
};

export const severityHue: Record<Severity, SymbolHue> = {
  critical: 'red',
  high: 'orange',
  medium: 'yellow',
  low: 'gray',
  unknown: 'gray',
};

export const statusLabel: Record<AlertStatus, string> = {
  open: 'Open',
  acknowledged: 'Acknowledged',
  dismissed: 'Dismissed',
  fixed: 'Fixed',
};

export const scopeLabel: Record<Scope, string> = {
  runtime: 'Runtime',
  ci: 'CI',
  dev: 'Development',
  unknown: 'Unknown scope',
};

export const coverageTone: Record<Coverage | 'unscanned', Tone> = {
  github: 'success',
  disabled: 'warning',
  no_permission: 'warning',
  token_unscoped: 'critical',
  unscanned: 'neutral',
};

export const coverageLabel: Record<Coverage | 'unscanned', string> = {
  github: 'Dependabot',
  disabled: 'Dependabot off',
  no_permission: 'No access',
  token_unscoped: 'Token lacks a scope',
  unscanned: 'Not scanned',
};

export const coverageHint: Record<Coverage | 'unscanned', string> = {
  github: 'Dependabot alerts are on and readable.',
  disabled: 'Dependabot alerts are turned off on this repository. Turn them on under its security settings on GitHub.',
  no_permission: "The token can't read this repository's Dependabot alerts.",
  token_unscoped: 'The token needs the security_events or repo scope to read Dependabot alerts.',
  unscanned: 'Not scanned yet.',
};

export interface Counts {
  critical: number;
  high: number;
  medium: number;
  low: number;
  unknown: number;
  kev: number;
  total: number;
}

export interface Filters {
  state: AlertStatus;
  severities: Severity[];
  scope: Scope | null;
  kev: boolean;
  q: string;
}

export interface RepoSummary {
  id: number;
  owner: string;
  name: string;
  fullName: string;
  url: string;
  coverage: Coverage | null;
  coverageLabel: string;
  scannedAt: string | null;
  errorCount: number;
  error: string | null;
}

export interface RepoCard extends RepoSummary {
  counts: Counts;
  lastSeenAt: string | null;
}

export interface AlertLink {
  label: string;
  href: string;
}

export interface Alert {
  id: number;
  repositoryId: number;
  canonicalId: string;
  cveId: string | null;
  ghsaId: string | null;
  package: string;
  ecosystem: string;
  manifestPath: string;
  scope: Scope;
  severity: Severity;
  cvss: number | null;
  cvssVector: string | null;
  epss: number | null;
  epssPercentile: number | null;
  kev: boolean;
  kevAddedAt: string | null;
  summary: string;
  description: string | null;
  vulnerableRange: string | null;
  fixedVersion: string | null;
  status: AlertStatus;
  dismissReason: string | null;
  acknowledgedAt: string | null;
  dismissedAt: string | null;
  fixedAt: string | null;
  firstSeenAt: string | null;
  lastSeenAt: string | null;
  publishedAt: string | null;
  links: AlertLink[];
}

export function coverageOf(coverage: Coverage | null): Coverage | 'unscanned' {
  return coverage ?? 'unscanned';
}

/** The worst thing in a set of counts, for a row's symbol and status. */
export function worst(counts: Counts): Severity | 'kev' | null {
  if (counts.kev) return 'kev';
  return severities.find((severity) => counts[severity] > 0) ?? null;
}

/** "1 exploited · 2 critical · 3 high", skipping zeros. */
export function countsLine(counts: Counts): string {
  const parts: string[] = [];
  if (counts.kev) parts.push(`${counts.kev} exploited`);
  for (const severity of severities) {
    if (counts[severity]) parts.push(`${counts[severity]} ${severityLabel[severity].toLowerCase()}`);
  }
  return parts.length ? parts.join(' · ') : 'No alerts';
}

/** The headline for a set of open alerts. */
export function boardState(counts: Counts): { label: string; tone: Tone } {
  if (counts.kev) return { label: `${counts.kev} actively exploited`, tone: 'critical' };
  if (counts.critical + counts.high) return { label: `${counts.critical + counts.high} critical or high`, tone: 'critical' };
  if (counts.total) return { label: `${counts.total} open`, tone: 'warning' };
  return { label: 'All clear', tone: 'success' };
}

export function hasFilters(filters: Filters): boolean {
  return filters.state !== 'open' || filters.severities.length > 0 || filters.scope !== null || filters.kev || filters.q !== '';
}

export function toggleSeverity(list: Severity[], severity: Severity, on: boolean): Severity[] {
  const next = on ? [...list, severity] : list.filter((item) => item !== severity);
  return severities.filter((item) => next.includes(item));
}

export type Query = Record<string, string | number | undefined>;

/** The URL query for a set of filters, defaults left out. */
export function filterQuery(filters: Filters, change: Partial<Filters> = {}): Query {
  const next = { ...filters, ...change };
  return {
    state: next.state === 'open' ? undefined : next.state,
    severity: next.severities.length ? next.severities.join(',') : undefined,
    scope: next.scope ?? undefined,
    kev: next.kev ? '1' : undefined,
    q: next.q.trim() || undefined,
  };
}

/** "Upgrade to 2.0.0" or "No fix released yet". */
export function fixLine(alert: Pick<Alert, 'fixedVersion'>): string {
  return alert.fixedVersion ? `Upgrade to ${alert.fixedVersion}` : 'No fix released yet';
}

/** "example-lib < 2.0.0 · Upgrade to 2.0.0". */
export function packageLine(alert: Pick<Alert, 'package' | 'vulnerableRange' | 'fixedVersion'>): string {
  const name = alert.vulnerableRange ? `${alert.package} ${alert.vulnerableRange}` : alert.package;
  return `${name} · ${fixLine(alert)}`;
}

/** "12.34% chance in 30 days, 97th percentile". */
export function epssText(epss: number | null, percentile: number | null): string | null {
  if (epss === null) return null;
  const chance = `${formatPercent(epss * 100)} chance in 30 days`;
  return percentile === null ? chance : `${chance}, ${ordinal(Math.round(percentile * 100))} percentile`;
}

function ordinal(n: number): string {
  const tens = n % 100;
  if (tens >= 11 && tens <= 13) return `${n}th`;
  return `${n}${['th', 'st', 'nd', 'rd'][n % 10] ?? 'th'}`;
}

export function cvssText(cvss: number | null): string | null {
  return cvss === null ? null : cvss.toFixed(1);
}

/** Reads the severities setting: names separated by commas. */
export function parseSeverities(text: string): Severity[] {
  const words = text.split(',').map((word) => word.trim().toLowerCase());
  return severities.filter((severity) => words.includes(severity));
}

export function severitiesText(list: Severity[]): string {
  return severities.filter((severity) => list.includes(severity)).join(', ');
}

/** "3 Dependabot · 1 Dependabot off", in a fixed order. */
export function coverageLine(coverage: Partial<Record<Coverage | 'unscanned', number>>): string {
  const order: (Coverage | 'unscanned')[] = ['github', 'disabled', 'no_permission', 'token_unscoped', 'unscanned'];
  const parts = order.filter((key) => coverage[key]).map((key) => `${coverage[key]} ${coverageLabel[key]}`);
  return parts.length ? parts.join(' · ') : 'No repositories watched';
}
