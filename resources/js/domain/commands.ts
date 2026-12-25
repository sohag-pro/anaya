// What the command palette offers: every enabled module, the create actions and every Settings
// section. An item's id is the address it opens, so running one is a visit.

import type { IconName, SymbolHue } from '@anaya/ui';
import type { Module } from './modules';
import type { SettingsSection } from './settings';

export interface Command {
  id: string;
  label: string;
  icon?: IconName;
  hue?: SymbolHue;
  detail?: string;
  keywords?: string[];
  shortcut?: string;
}

export interface CommandSection {
  id: string;
  label: string;
  items: Command[];
}

/** Create actions, each landing on its module's page with the form open. */
const creates: { module: string; label: string; href: string; keywords: string[] }[] = [
  { module: 'tasks', label: 'New task', href: '/tasks?create=1', keywords: ['add', 'todo', 'reminder'] },
  { module: 'notes', label: 'New note', href: '/notes?create=1', keywords: ['add', 'capture', 'clip'] },
  { module: 'money', label: 'Add expense', href: '/money?create=1', keywords: ['spend', 'new', 'cost'] },
  { module: 'people', label: 'New person', href: '/people/new', keywords: ['add', 'contact'] },
];

export function commandSections(modules: Module[], settings: SettingsSection[]): CommandSection[] {
  const enabled = modules.filter((module) => module.enabled);
  const byId = new Map(enabled.map((module) => [module.id, module]));
  return [
    {
      id: 'go',
      label: 'Go to',
      items: enabled.map((module) => ({
        id: module.route,
        label: module.label,
        icon: module.icon,
        hue: module.hue,
        keywords: module.group ? [module.group] : undefined,
      })),
    },
    {
      id: 'create',
      label: 'Create',
      items: creates.flatMap((create) => {
        const module = byId.get(create.module);
        return module
          ? [
              {
                id: create.href,
                label: create.label,
                icon: 'plus' as IconName,
                hue: module.hue,
                keywords: create.keywords,
              },
            ]
          : [];
      }),
    },
    {
      id: 'settings',
      label: 'Settings',
      items: settings.map((section) => ({
        id: section.route,
        label: `${section.title} settings`,
        icon: section.icon,
        hue: section.hue,
        detail: section.subtitle,
      })),
    },
  ];
}

/** One server search hit, as `GET /search` returns it. */
export interface SearchHit {
  kind: 'task' | 'note' | 'person' | 'expense';
  title: string;
  detail: string | null;
  href: string;
}

const hitSection: Record<SearchHit['kind'], { label: string; module: string }> = {
  task: { label: 'Tasks', module: 'tasks' },
  note: { label: 'Notes', module: 'notes' },
  person: { label: 'People', module: 'people' },
  expense: { label: 'Money', module: 'money' },
};

/** Groups search hits by kind, in a fixed order, with the module's icon and hue. */
export function hitSections(hits: SearchHit[], modules: Module[]): CommandSection[] {
  const kinds = Object.keys(hitSection) as SearchHit['kind'][];
  return kinds.flatMap((kind) => {
    const items = hits.filter((hit) => hit.kind === kind);
    if (items.length === 0) return [];
    const module = modules.find((candidate) => candidate.id === hitSection[kind].module);
    return [
      {
        id: `found-${kind}`,
        label: hitSection[kind].label,
        items: items.map((hit) => ({
          id: hit.href,
          label: hit.title,
          detail: hit.detail ?? undefined,
          icon: module?.icon,
          hue: module?.hue,
        })),
      },
    ];
  });
}

/**
 * "Ask the Assistant". With nothing typed it is one of the palette's own commands; once two or more characters are
 * typed it asks that text, landing on the Assistant with the composer filled in. Empty when the Assistant is off.
 */
export function askSection(text: string, modules: Module[]): CommandSection[] {
  const module = modules.find((candidate) => candidate.id === 'assistant' && candidate.enabled);
  if (!module) return [];
  const question = text.trim();
  if (question.length < 2) {
    return [
      {
        id: 'ask',
        label: 'Assistant',
        items: [
          {
            id: '/assistant?ask=',
            label: 'Ask the Assistant',
            icon: module.icon,
            hue: module.hue,
            keywords: ['question', 'chat', 'brief', 'plan'],
          },
        ],
      },
    ];
  }
  return [
    {
      id: 'ask-text',
      label: 'Assistant',
      items: [
        {
          id: `/assistant?ask=${encodeURIComponent(question)}`,
          label: `Ask the Assistant: ${question}`,
          icon: module.icon,
          hue: module.hue,
        },
      ],
    },
  ];
}
