import type { StatusLabelProps } from '@anaya/ui';

export type AssistantRole = 'owner' | 'assistant';
export type AssistantStatus = 'pending' | 'done' | 'failed';
export type SourceKind = 'note' | 'task' | 'person' | 'expense';

export interface AssistantSource {
  kind: SourceKind;
  id: number;
  title: string;
}

export interface AssistantAction {
  action: string;
  label: string;
}

export interface PlanItem {
  taskId: number;
  title: string;
  start: string;
  end: string;
  reason: string;
  action: 'keep' | 'reschedule' | 'drop_suggestion';
  newPriority: string | null;
  rewriteTitle: string | null;
}

export interface AssistantMessage {
  id: number;
  role: AssistantRole;
  body: string;
  status: AssistantStatus;
  mode: string;
  sources: AssistantSource[];
  payload: Record<string, unknown> | null;
  channel: 'web' | 'whatsapp';
  actions: AssistantAction[];
  createdAt: string;
}

export interface AssistantSession {
  id: number;
  title: string | null;
  summary: string | null;
  lastMessageAt: string | null;
  createdAt: string;
  archived: boolean;
  messageCount: number;
}

export interface SearchHit {
  messageId: number;
  sessionId: number;
  sessionTitle: string | null;
  role: AssistantRole;
  body: string;
  createdAt: string;
}

/** A piece of a reply: plain text, or a record the reply cites. */
export type Segment = { text: string } | { source: AssistantSource };

const MARKER = /\[\[(note|task|person|expense):(\d{1,12})\]\]/g;

/** Splits a reply at its citation markers. A marker naming no listed source is dropped. */
export function segments(body: string, sources: AssistantSource[]): Segment[] {
  const out: Segment[] = [];
  let last = 0;
  for (const match of body.matchAll(MARKER)) {
    const at = match.index ?? 0;
    if (at > last) out.push({ text: body.slice(last, at) });
    const source = sources.find((item) => item.kind === match[1] && item.id === Number(match[2]));
    if (source) out.push({ source });
    last = at + match[0].length;
  }
  if (last < body.length) out.push({ text: body.slice(last) });
  return out;
}

/** Where a cited record opens. */
export function sourceHref(source: AssistantSource): string {
  switch (source.kind) {
    case 'note':
      return `/notes/${source.id}`;
    case 'person':
      return `/people/${source.id}`;
    case 'task':
      return '/tasks';
    default:
      return '/money';
  }
}

/** The label under a reply that says where its answer came from. */
export function modeChip(message: AssistantMessage): StatusLabelProps | null {
  if (message.role !== 'assistant') return null;
  if (message.status === 'pending') return { tone: 'info', label: 'Thinking', live: true };
  switch (message.mode) {
    case 'notes':
      return { tone: 'success', label: 'From your notes' };
    case 'general':
      return { tone: 'neutral', label: 'General knowledge, not from your notes' };
    case 'brief':
      return { hue: 'blue', label: 'Brief' };
    case 'plan':
      return { hue: 'indigo', label: 'Day plan' };
    case 'capture':
      return { hue: 'yellow', label: 'Save this?' };
    case 'coach':
      return { tone: 'warning', label: 'Limit coach' };
    case 'error':
      return { tone: 'critical', label: 'Not answered' };
    default:
      return null;
  }
}

/** The plan's blocks, when the reply is a day plan. */
export function planItems(message: AssistantMessage): PlanItem[] {
  if (message.mode !== 'plan' || !message.payload) return [];
  const items = message.payload.items;
  return Array.isArray(items) ? (items as PlanItem[]) : [];
}

/** Where a plan or capture card stands, in words. */
export function cardState(message: AssistantMessage): string | null {
  const state = message.payload?.state;
  if (message.mode === 'plan') {
    if (state === 'applied') return 'Applied to your tasks.';
    if (state === 'undone') return 'Undone.';
    if (state === 'dismissed') return 'Dismissed.';
  }
  if (message.mode === 'capture' && state === 'cancelled') return 'Nothing saved.';
  return null;
}

/** Whether a reply can be filed in Notes. */
export function canSave(message: AssistantMessage): boolean {
  return (
    message.role === 'assistant' &&
    message.status === 'done' &&
    message.mode !== 'capture' &&
    message.payload?.savedNoteId === undefined
  );
}

export function sessionTitle(session: AssistantSession): string {
  return session.title?.trim() || 'New conversation';
}

export type SessionGroup = 'Now' | 'Today' | 'Yesterday' | 'Older';

function dayStart(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/** Sessions grouped as the list shows them: the open one, then today, yesterday and older. */
export function groupSessions(
  sessions: AssistantSession[],
  now: Date = new Date(),
): { group: SessionGroup; sessions: AssistantSession[] }[] {
  const today = dayStart(now);
  const yesterday = today - 86_400_000;
  const order: SessionGroup[] = ['Now', 'Today', 'Yesterday', 'Older'];
  const buckets = new Map<SessionGroup, AssistantSession[]>(order.map((group) => [group, []]));
  for (const session of sessions) {
    const at = new Date(session.lastMessageAt ?? session.createdAt).getTime();
    const group: SessionGroup = !session.archived
      ? 'Now'
      : at >= today
        ? 'Today'
        : at >= yesterday
          ? 'Yesterday'
          : 'Older';
    buckets.get(group)?.push(session);
  }
  return order.flatMap((group) => {
    const items = buckets.get(group) ?? [];
    return items.length ? [{ group, sessions: items }] : [];
  });
}

/** Whether any reply is still being written, so the page keeps checking. */
export function isWaiting(messages: AssistantMessage[]): boolean {
  return messages.some((message) => message.status === 'pending');
}
