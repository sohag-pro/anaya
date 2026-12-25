import type { StatusLabelProps } from '@anaya/ui';

export type WaDirection = 'in' | 'out';

export type WaStatus =
  | 'queued'
  | 'sent'
  | 'delivered'
  | 'read'
  | 'failed'
  | 'skipped_window'
  | 'held'
  | 'received'
  | 'processed';

export interface WaMedia {
  mime: string | null;
  filename: string | null;
  voice: boolean;
  sizeBytes: number | null;
  noteId: number | null;
  packetId: number | null;
  saved: boolean;
  skipped: string | null;
}

export interface WhatsAppMessage {
  id: number;
  direction: WaDirection;
  kind: string;
  body: string;
  status: WaStatus;
  error: string | null;
  sentAt: string | null;
  statusAt: string | null;
  createdAt: string;
  alert: string | null;
  template: boolean;
  card: string | null;
  buttons: string[];
  replyId: string | null;
  media: WaMedia | null;
}

export interface WaWindow {
  open: boolean;
  until: string | null;
  lastInbound: string | null;
  lastOutbound: string | null;
}

export const directions: { id: 'all' | WaDirection; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'in', label: 'From you' },
  { id: 'out', label: 'From Anaya' },
];

const statusText: Record<WaStatus, string> = {
  queued: 'Sending',
  sent: 'Sent',
  delivered: 'Delivered',
  read: 'Read',
  failed: 'Failed',
  skipped_window: 'Skipped',
  held: 'Waiting',
  received: 'New',
  processed: 'Handled',
};

const statusTone: Record<WaStatus, StatusLabelProps['tone']> = {
  queued: 'info',
  sent: 'neutral',
  delivered: 'neutral',
  read: 'success',
  failed: 'critical',
  skipped_window: 'warning',
  held: 'warning',
  received: 'info',
  processed: 'success',
};

export function statusChip(status: WaStatus): { label: string; tone: StatusLabelProps['tone'] } {
  return { label: statusText[status], tone: statusTone[status] };
}

const kindText: Record<string, string> = {
  text: 'Message',
  interactive: 'Card',
  template: 'Template',
  button_reply: 'Button',
  image: 'Photo',
  video: 'Video',
  document: 'Document',
  voice: 'Voice note',
  audio: 'Audio',
  sticker: 'Sticker',
  location: 'Location',
};

/** A short name for what the message is. */
export function kindLabel(kind: string): string {
  return kindText[kind] ?? 'Other';
}

/** The row title: who wrote it and what it is. */
export function messageTitle(message: WhatsAppMessage): string {
  const who = message.direction === 'in' ? 'You' : 'Anaya';
  return `${who} · ${kindLabel(message.kind)}`;
}

/** The body on one line, cut at `max` characters, with a stand-in for media without a caption. */
export function preview(message: WhatsAppMessage, max = 90): string {
  const line = message.body.replace(/\s+/g, ' ').trim();
  if (!line) {
    if (message.media?.filename) return message.media.filename;
    return message.media ? kindLabel(message.kind) : '';
  }
  return line.length > max ? `${line.slice(0, max - 1).trimEnd()}…` : line;
}

/** What happened to the message beyond its status, or null when there is nothing to say. */
export function detailLine(message: WhatsAppMessage): string | null {
  if (message.error) return message.error;
  if (message.status === 'skipped_window') return 'Not sent: WhatsApp was closed and it was not urgent';
  if (message.status === 'held') return 'Waits for your next message, then follows the template';
  if (message.template) return 'Sent as the template because WhatsApp was closed';
  if (message.media?.skipped) return `Not saved: ${message.media.skipped}`;
  if (message.media?.packetId) return 'Saved to Notes in a packet';
  if (message.media?.noteId) return 'Saved to Notes';
  if (message.media?.saved) return 'Voice note kept';
  if (message.buttons.length) return `Buttons: ${message.buttons.join(', ')}`;
  return null;
}

/** Where a saved album item opens in Notes. */
export function noteHref(media: WaMedia): string | null {
  if (media.packetId) return `/notes/packets/${media.packetId}`;
  if (media.noteId) return `/notes/${media.noteId}`;
  return null;
}

/** Whole minutes from `now` until `until`, never below zero. */
export function minutesUntil(until: string, now: Date = new Date()): number {
  return Math.max(0, Math.floor((new Date(until).getTime() - now.getTime()) / 60_000));
}

/** The window in a few words: open with the time left, or closed. */
export function windowLine(window: WaWindow, now: Date = new Date()): { label: string; tone: StatusLabelProps['tone'] } {
  if (!window.open || !window.until) {
    return {
      label: window.lastInbound ? 'Closed: send any message to open it' : 'Closed: you have not written yet',
      tone: 'neutral',
    };
  }
  const minutes = minutesUntil(window.until, now);
  const hours = Math.floor(minutes / 60);
  const left = hours >= 1 ? `${hours} h ${minutes % 60} min` : `${minutes} min`;
  return { label: `Open for ${left}`, tone: minutes <= 60 ? 'warning' : 'success' };
}
