// Mail: types for the Mail screen and the rules for how a gated mail reads.

import type { Tone } from '@anaya/ui';

export type Verdict = 'now' | 'digest' | 'ignore';
export type VerdictSource = 'rule' | 'model' | 'fallback';
export type Delivery = 'pending' | 'sent' | 'digested' | 'skipped';
export type MailFilter = 'all' | Verdict | 'pending';

export interface Mail {
  id: number;
  subject: string | null;
  fromName: string | null;
  fromEmail: string | null;
  person: { id: number; name: string; vip: boolean } | null;
  account: string | null;
  receivedAt: string;
  verdict: Verdict | null;
  source: VerdictSource | null;
  confidence: number | null;
  summary: string | null;
  rule: string | null;
  delivery: Delivery;
  bulk: boolean;
  taskId: number | null;
  expenseId: number | null;
}

export interface MailDetail extends Mail {
  body: string | null;
  actions: { action: string; at: string }[];
}

export interface Account {
  id: number;
  email: string;
  provider: 'gmail' | 'imap';
  host: string;
  port: number;
  encryption: 'ssl' | 'starttls' | 'none';
  validateCert: boolean;
  enabled: boolean;
  pollSeconds: number;
  lastCheckedAt: string | null;
  lastError: string | null;
}

export interface Rule {
  id: number;
  kind: 'mute' | 'vip';
  pattern: string;
}

export const verdictLabel: Record<Verdict, string> = {
  now: 'Now',
  digest: 'Digest',
  ignore: 'Ignored',
};

export const verdictTone: Record<Verdict, Tone> = {
  now: 'critical',
  digest: 'info',
  ignore: 'neutral',
};

export const deliveryLabel: Record<Delivery, string> = {
  pending: 'Waiting',
  sent: 'Alerted',
  digested: 'In a digest',
  skipped: 'Not sent',
};

export const filterLabel: Record<MailFilter, string> = {
  all: 'All',
  now: 'Now',
  digest: 'Digest',
  ignore: 'Ignored',
  pending: 'Waiting',
};

/** The subject, or a stand-in when the mail has none. */
export function subjectOf(mail: Pick<Mail, 'subject'>): string {
  return mail.subject?.trim() || '(no subject)';
}

/** Who sent it: the name, then the address, then the person in People when they differ. */
export function senderLine(mail: Pick<Mail, 'fromName' | 'fromEmail' | 'person'>): string {
  const sender = mail.fromName || mail.fromEmail || 'Unknown sender';
  const person = mail.person && mail.person.name !== sender ? ` (${mail.person.name})` : '';
  return `${sender}${person}`;
}

/** Who decided the verdict, with the model's confidence or the rule's reason. */
export function sourceLine(mail: Pick<Mail, 'source' | 'confidence' | 'rule'>): string | null {
  switch (mail.source) {
    case 'rule':
      return mail.rule ? `Rule: ${mail.rule}` : 'Rule';
    case 'model':
      return mail.confidence !== null ? `Model, ${Math.round(mail.confidence * 100)}% sure` : 'Model';
    case 'fallback':
      return 'Keywords';
    default:
      return null;
  }
}

/** An account's state: its last error, paused, or when it was last checked. */
export function accountState(account: Pick<Account, 'enabled' | 'lastError' | 'lastCheckedAt'>): {
  label: string;
  tone: Tone;
} {
  if (!account.enabled) return { label: 'Paused', tone: 'neutral' };
  if (account.lastError) return { label: account.lastError, tone: 'critical' };
  if (!account.lastCheckedAt) return { label: 'Not checked yet', tone: 'neutral' };
  return { label: 'Online', tone: 'success' };
}

/** Normalises the digest hours typed or picked as a list such as "8, 11, 14". */
export function hoursText(hours: number[]): string {
  return [...new Set(hours.filter((hour) => Number.isInteger(hour) && hour >= 0 && hour < 24))]
    .sort((a, b) => a - b)
    .join(', ');
}

/** The hours in a saved digest setting. */
export function parseHours(text: string): number[] {
  return [
    ...new Set(
      text
        .split(/[^0-9]+/)
        .filter(Boolean)
        .map(Number)
        .filter((hour) => hour >= 0 && hour < 24),
    ),
  ].sort((a, b) => a - b);
}
