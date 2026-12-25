// Money: types for the ledger screens and the rules for how an expense reads.

import type { Tone } from '@anaya/ui';
import { formatMoney } from '../lib/format.ts';

export interface CategoryRef {
  id: number;
  name: string;
  icon: string | null;
}

export interface Category extends CategoryRef {
  budget: number | null;
  keywords: string[];
  archived: boolean;
}

export interface Source {
  id: number;
  label: string;
  kind: string;
}

export interface Expense {
  id: number;
  status: 'pending' | 'logged' | 'discarded';
  discardReason: string | null;
  kind: string;
  origin: string;
  spentOn: string;
  spentTime: string | null;
  merchant: string | null;
  amount: number;
  currency: string;
  amountText: string;
  amountBdt: number | null;
  fee: number;
  total: number | null;
  fxSource: string;
  category: CategoryRef | null;
  suggestions: number[];
  tags: string[];
  source: Source | null;
  noteId: number | null;
  note: string | null;
  sourceText: string | null;
  parser: string | null;
  possibleDuplicateOf: number | null;
}

export interface Budget {
  categoryId: number;
  name: string;
  icon: string | null;
  budget: number;
  spent: number;
  percent: number;
  state: 'ok' | 'warn' | 'over';
}

export interface Summary {
  month: number;
  previous: number;
  change: number | null;
  today: number;
  pending: number;
  rateNeeded: number;
  top: (CategoryRef & { total: number }) | null;
}

export const budgetTone: Record<Budget['state'], Tone> = { ok: 'success', warn: 'warning', over: 'critical' };

/** The amount as the owner sees it: BDT, or the original with its BDT value. */
export function amountLine(expense: Pick<Expense, 'amount' | 'currency' | 'amountBdt' | 'fee' | 'fxSource'>): string {
  if (expense.currency === 'BDT') return formatMoney(expense.amount + expense.fee, 'BDT');
  const original = formatMoney(expense.amount, expense.currency);
  if (expense.amountBdt === null) return `${original} · needs a BDT amount`;
  const approx = expense.fxSource === 'rate' ? '≈ ' : '';
  return `${original} · ${approx}${formatMoney(expense.amountBdt + expense.fee, 'BDT')}`;
}

/** "12% more than this time last month". */
export function changeLine(summary: Pick<Summary, 'change' | 'previous'>): string {
  if (summary.change === null) return summary.previous === 0 ? 'Nothing logged by now last month' : '';
  if (summary.change === 0) return 'The same as this time last month';
  const more = summary.change > 0;
  return `${Math.abs(summary.change)}% ${more ? 'more' : 'less'} than this time last month`;
}

/** "৳3,250 of ৳5,000 · 65%", with what is left or how far over. */
export function budgetLine(budget: Pick<Budget, 'spent' | 'budget' | 'percent'>): string {
  const left = budget.budget - budget.spent;
  const tail = left >= 0 ? `${formatMoney(left)} left` : `${formatMoney(-left)} over`;
  return `${formatMoney(budget.spent)} of ${formatMoney(budget.budget)} · ${tail}`;
}

/** Why a pending expense can't be logged in one tap, or null when it can. */
export function blocker(expense: Pick<Expense, 'category' | 'kind' | 'possibleDuplicateOf'>): string | null {
  if (expense.possibleDuplicateOf !== null) return `Looks like #${expense.possibleDuplicateOf}`;
  if (expense.kind === 'withdrawal') return 'A withdrawal: say what it was for';
  if (expense.category === null) return 'Needs a category';
  return null;
}

export const reasonLabel: Record<string, string> = {
  not_expense: 'Not an expense',
  self_transfer: 'Moved to my own account',
  cash: 'Cash withdrawal',
  duplicate: 'Duplicate',
};

/** Turns a typed amount such as "1,250.50" into minor units, or null. */
export function parseMajor(text: string, currency = 'BDT'): number | null {
  const clean = text.replace(/[,\s৳$]/g, '').replace(/^(tk|bdt)\.?/i, '');
  if (!/^\d+(\.\d+)?$/.test(clean)) return null;
  const exp = { JPY: 0, KRW: 0, KWD: 3, BHD: 3, OMR: 3 }[currency] ?? 2;
  return Math.round(Number(clean) * 10 ** exp);
}

/** Minor units back to a typed amount for an edit field. */
export function majorText(minor: number | null, currency = 'BDT'): string {
  if (minor === null) return '';
  const exp = { JPY: 0, KRW: 0, KWD: 3, BHD: 3, OMR: 3 }[currency] ?? 2;
  const major = minor / 10 ** exp;
  return Number.isInteger(major) ? String(major) : major.toFixed(exp);
}
