// Every keyboard shortcut, in one place (design doc §9.3). The command palette lists them.
// No single keys and no combinations browsers keep for themselves.

export type ShortcutId = 'palette';

export interface Shortcut {
  id: ShortcutId;
  label: string;
  /** The key, matched case-insensitively. */
  key: string;
}

export const shortcuts: Shortcut[] = [{ id: 'palette', label: 'Open the command palette', key: 'k' }];

interface KeyLike {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

/** ⌘ on Apple devices, Ctrl elsewhere. */
export function isApple(platform: string): boolean {
  return /mac|iphone|ipad|ipod/i.test(platform);
}

/** The shortcut an event presses, if any: ⌘ or Ctrl with the key, nothing else held. */
export function shortcutFor(event: KeyLike, apple: boolean): ShortcutId | null {
  const command = apple ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!command || event.altKey || event.shiftKey) return null;
  return shortcuts.find((shortcut) => shortcut.key === event.key.toLowerCase())?.id ?? null;
}

/** How a shortcut reads on this device: "⌘K" or "Ctrl+K". */
export function shortcutLabel(id: ShortcutId, apple: boolean): string {
  const key = shortcuts.find((shortcut) => shortcut.id === id)?.key.toUpperCase() ?? '';
  return apple ? `⌘${key}` : `Ctrl+${key}`;
}
