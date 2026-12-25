import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  boardState,
  countsLine,
  coverageLine,
  epssText,
  filterQuery,
  fixLine,
  hasFilters,
  packageLine,
  parseSeverities,
  severitiesText,
  toggleSeverity,
  worst,
  type Counts,
  type Filters,
} from './security.ts';

const none: Counts = { critical: 0, high: 0, medium: 0, low: 0, unknown: 0, kev: 0, total: 0 };
const base: Filters = { state: 'open', severities: [], scope: null, kev: false, q: '' };

test('counts read worst first and skip zeros', () => {
  assert.equal(countsLine(none), 'No alerts');
  assert.equal(countsLine({ ...none, kev: 1, critical: 1, low: 2, unknown: 1, total: 4 }), '1 exploited · 1 critical · 2 low · 1 unrated');
  assert.equal(worst(none), null);
  assert.equal(worst({ ...none, medium: 1, low: 1 }), 'medium');
  assert.equal(worst({ ...none, kev: 1, low: 1 }), 'kev');
});

test('the headline leads with exploited, then critical and high', () => {
  assert.deepEqual(boardState(none), { label: 'All clear', tone: 'success' });
  assert.deepEqual(boardState({ ...none, medium: 2, total: 2 }), { label: '2 open', tone: 'warning' });
  assert.deepEqual(boardState({ ...none, critical: 1, high: 2, total: 3 }), { label: '3 critical or high', tone: 'critical' });
  assert.deepEqual(boardState({ ...none, kev: 1, critical: 1, total: 1 }), { label: '1 actively exploited', tone: 'critical' });
});

test('filters leave defaults out of the URL', () => {
  assert.deepEqual(filterQuery(base), { state: undefined, severity: undefined, scope: undefined, kev: undefined, q: undefined });
  assert.deepEqual(filterQuery(base, { state: 'fixed', severities: ['high', 'critical'], kev: true, q: ' api ' }), {
    state: 'fixed',
    severity: 'high,critical',
    scope: undefined,
    kev: '1',
    q: 'api',
  });
  assert.equal(hasFilters(base), false);
  assert.equal(hasFilters({ ...base, scope: 'dev' }), true);
});

test('severity toggles keep the severity order', () => {
  assert.deepEqual(toggleSeverity(['low'], 'critical', true), ['critical', 'low']);
  assert.deepEqual(toggleSeverity(['critical', 'low'], 'critical', false), ['low']);
  assert.deepEqual(parseSeverities('High, critical, nonsense'), ['critical', 'high']);
  assert.equal(severitiesText(['unknown', 'critical']), 'critical, unknown');
});

test('package and fix lines say what to do', () => {
  const alert = { package: 'example-lib', vulnerableRange: '< 2.0.0', fixedVersion: '2.0.0' };
  assert.equal(packageLine(alert), 'example-lib < 2.0.0 · Upgrade to 2.0.0');
  assert.equal(packageLine({ ...alert, vulnerableRange: null, fixedVersion: null }), 'example-lib · No fix released yet');
  assert.equal(fixLine({ fixedVersion: null }), 'No fix released yet');
});

test('exploit chances read as a percent with a percentile', () => {
  assert.equal(epssText(null, null), null);
  assert.equal(epssText(0.1234, 0.97), '12.34% chance in 30 days, 97th percentile');
  assert.equal(epssText(0.002, 0.42), '0.2% chance in 30 days, 42nd percentile');
  assert.equal(epssText(0.5, 0.11), '50% chance in 30 days, 11th percentile');
  assert.equal(epssText(0.05, null), '5% chance in 30 days');
});

test('coverage lines count each kind in order', () => {
  assert.equal(coverageLine({}), 'No repositories watched');
  assert.equal(coverageLine({ unscanned: 1, github: 3, disabled: 1 }), '3 Dependabot · 1 Dependabot off · 1 Not scanned');
});
