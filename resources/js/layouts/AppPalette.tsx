import { CommandPalette, type CommandGroup } from '@anaya/ui';
import { router } from '@inertiajs/react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { askSection, commandSections, hitSections, type SearchHit } from '../domain/commands';
import { modules } from '../domain/modules';
import { settingsSections } from '../domain/settings';
import { isApple, shortcutFor, shortcutLabel } from '../domain/shortcuts';

/** Waits this long after the last key before asking the server. */
const SEARCH_DELAY_MS = 200;

/** The ⌘K palette: Ask the Assistant, every module, create action and Settings section, plus server search hits. */
export function AppPalette({ isOpen, onOpenChange }: { isOpen: boolean; onOpenChange(isOpen: boolean): void }) {
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [typed, setTyped] = useState('');
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const asked = useRef(0);
  const apple = typeof navigator !== 'undefined' && isApple(navigator.platform);
  // Touch screens have no keyboard to press it on, so only a fine pointer gets the hint.
  const keyboard = typeof window !== 'undefined' && window.matchMedia('(pointer: fine)').matches;

  // ⌘K anywhere, Ctrl+K off Apple devices. A second press closes it.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (shortcutFor(event, apple) !== 'palette') return;
      event.preventDefault();
      onOpenChange(!isOpen);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [apple, isOpen, onOpenChange]);

  const base = useMemo(() => commandSections(modules, settingsSections), []);

  const search = (text: string) => {
    setTyped(text);
    clearTimeout(timer.current);
    const q = text.trim();
    const ask = ++asked.current;
    if (q.length < 2) {
      setHits([]);
      return;
    }
    timer.current = setTimeout(async () => {
      const response = await fetch(`/search?q=${encodeURIComponent(q)}`, {
        headers: { Accept: 'application/json' },
        credentials: 'same-origin',
      }).catch(() => null);
      const data = response?.ok ? ((await response.json()) as { hits: SearchHit[] }) : { hits: [] };
      // A slower answer to an older query never replaces a newer one.
      if (ask === asked.current) setHits(data.hits);
    }, SEARCH_DELAY_MS);
  };

  const groups: CommandGroup[] = [...askSection(typed, modules), ...base, ...hitSections(hits, modules)];

  return (
    <CommandPalette
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      groups={groups}
      placeholder={keyboard ? `Search or jump to… (${shortcutLabel('palette', apple)})` : undefined}
      onInputChange={search}
      onAction={(href) => router.visit(href)}
    />
  );
}
