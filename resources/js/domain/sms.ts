import type { StatusLabelProps } from '@anaya/ui';

export type SmsClass = 'pending' | 'expense' | 'otp' | 'important' | 'ignored';

export interface SmsOutcome {
  expenseIds: number[];
  recognizedUnparsed: boolean;
  webPushSent: boolean | null;
  otpDelivery: string | null;
  noteId: number | null;
}

export interface SmsMessage {
  id: number;
  sender: string | null;
  body: string;
  sim: string | null;
  sentAt: string | null;
  receivedAt: string;
  classification: SmsClass;
  outcome: SmsOutcome;
  battery: number | null;
  power: string | null;
  network: string | null;
}

export const classes: { id: SmsClass; label: string }[] = [
  { id: 'expense', label: 'Expenses' },
  { id: 'otp', label: 'Codes' },
  { id: 'important', label: 'Important' },
  { id: 'ignored', label: 'Ignored' },
  { id: 'pending', label: 'Waiting' },
];

const classText: Record<SmsClass, string> = {
  pending: 'Waiting',
  expense: 'Expense',
  otp: 'Code',
  important: 'Important',
  ignored: 'Ignored',
};

const classTone: Record<SmsClass, StatusLabelProps['tone']> = {
  pending: 'info',
  expense: 'success',
  otp: 'warning',
  important: 'info',
  ignored: 'neutral',
};

export function classChip(classification: SmsClass): { label: string; tone: StatusLabelProps['tone'] } {
  return { label: classText[classification], tone: classTone[classification] };
}

/** The body on one line, cut at `max` characters. */
export function preview(body: string, max = 90): string {
  const line = body.replace(/\s+/g, ' ').trim();
  return line.length > max ? `${line.slice(0, max - 1).trimEnd()}…` : line;
}

const deliveryText: Record<string, string> = {
  push: 'Code sent to your browsers',
  no_browsers: 'No browser to send the code to',
  disabled: 'Code alerts are off',
};

/** What routing did, in a few words, or null when there is nothing to say. */
export function outcomeLine(message: SmsMessage): string | null {
  const { outcome } = message;
  if (outcome.expenseIds.length) {
    return outcome.expenseIds.length === 1 ? 'Added 1 expense' : `Added ${outcome.expenseIds.length} expenses`;
  }
  if (outcome.recognizedUnparsed) return 'Looks like a bank SMS, but no template could read it';
  if (outcome.otpDelivery) return deliveryText[outcome.otpDelivery] ?? `Code not delivered: ${outcome.otpDelivery}`;
  if (outcome.noteId) return 'Saved to Notes';
  return null;
}

/** Where an expense from this SMS opens in Money. */
export function expenseHref(id: number): string {
  return `/money?focus=${id}`;
}

/** The phone's state when the SMS arrived: SIM, battery, charging and network. */
export function deviceLine(message: SmsMessage): string | null {
  const charging = message.power === 'true' ? 'charging' : message.power === 'false' ? null : message.power;
  const battery = message.battery !== null ? `${message.battery}%${charging ? `, ${charging}` : ''}` : charging;
  const parts = [message.sim, battery, message.network].filter((part): part is string => Boolean(part));
  return parts.length ? parts.join(' · ') : null;
}
