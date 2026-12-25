import type { IconName, StatusLabelProps, SymbolHue } from '@anaya/ui';

export type NoteKind = 'image' | 'text' | 'doc' | 'video' | 'link';
export type NoteStatus = 'queued' | 'extracting' | 'cataloging' | 'embedding' | 'ready' | 'failed';

export interface NoteCard {
  id: number;
  kind: NoteKind;
  title: string;
  caption: string | null;
  status: NoteStatus;
  error: string | null;
  tag: string | null;
  excerpt: string | null;
  host: string | null;
  fileName: string | null;
  sizeBytes: number;
  hasFile: boolean;
  packet: { id: number; title: string } | null;
  createdAt: string;
  deletedAt: string | null;
}

export interface PacketCard {
  id: number;
  title: string;
  caption: string | null;
  status: string;
  count: number;
  busy: number;
  cover: number | null;
  tag: string | null;
  createdAt: string;
  deletedAt: string | null;
}

export type Item = { type: 'note'; note: NoteCard } | { type: 'packet'; packet: PacketCard };

export const kindLabel: Record<NoteKind, string> = {
  image: 'Image',
  text: 'Text',
  doc: 'Document',
  video: 'Video',
  link: 'Link',
};

export const kindIcon: Record<NoteKind | 'packet', IconName> = {
  image: 'image',
  text: 'file-text',
  doc: 'file',
  video: 'video',
  link: 'link',
  packet: 'folder',
};

export const kindHue: Record<NoteKind | 'packet', SymbolHue> = {
  image: 'pink',
  text: 'yellow',
  doc: 'blue',
  video: 'purple',
  link: 'teal',
  packet: 'orange',
};

const statusText: Record<string, string> = {
  queued: 'Waiting',
  extracting: 'Reading',
  awaiting: 'Waiting',
  cataloging: 'Cataloging',
  embedding: 'Indexing',
  failed: 'Failed',
};

/** The status chip for a note or packet that isn't ready, or null when it is. */
export function statusChip(status: string): { label: string; tone: StatusLabelProps['tone'] } | null {
  if (status === 'ready') return null;
  return { label: statusText[status] ?? 'Waiting', tone: status === 'failed' ? 'critical' : 'info' };
}

export function inFlight(status: string): boolean {
  return status !== 'ready' && status !== 'failed';
}

const units = ['bytes', 'KB', 'MB', 'GB'];

/** "812 bytes", "4.2 MB". */
export function formatBytes(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0
    ? `${value} ${value === 1 ? 'byte' : 'bytes'}`
    : `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

/** The kind and where it came from: "Link · example.com", "Document · report.pdf · 1.2 MB". */
export function noteSource(note: Pick<NoteCard, 'kind' | 'host' | 'fileName' | 'sizeBytes'>): string {
  const parts: string[] = [kindLabel[note.kind] ?? 'Note'];
  if (note.kind === 'link' && note.host) parts.push(note.host);
  else if (note.fileName && note.kind !== 'text') parts.push(note.fileName);
  if (note.sizeBytes > 0 && note.kind !== 'link' && note.kind !== 'text') parts.push(formatBytes(note.sizeBytes));
  return parts.join(' · ');
}

/** "1 item", "4 items". */
export function itemCount(count: number): string {
  return count === 1 ? '1 item' : `${count} items`;
}

/** The address of a note's file, inline or as a download. */
export function fileUrl(id: number, download = false): string {
  return `/notes/${id}/file${download ? '?download=1' : ''}`;
}
