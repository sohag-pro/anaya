import { test } from 'node:test';
import assert from 'node:assert/strict';
import { commandSections, hitSections } from './commands.ts';
import type { Module } from './modules.ts';

const modules: Module[] = [
  { id: 'tasks', label: 'Tasks', icon: 'tasks', hue: 'blue', group: 'Life', route: '/tasks', enabled: true },
  { id: 'money', label: 'Money', icon: 'money', hue: 'mint', group: 'Life', route: '/money', enabled: true },
  { id: 'notes', label: 'Notes', icon: 'notes', hue: 'yellow', group: 'Life', route: '/notes', enabled: false },
];

test('the palette offers enabled modules, their create actions and settings', () => {
  const sections = commandSections(modules, [
    { title: 'Money', subtitle: 'Budgets', icon: 'money', hue: 'mint', route: '/settings/money' },
  ]);
  assert.deepEqual(
    sections.map((section) => section.items.map((item) => item.id)),
    [['/tasks', '/money'], ['/tasks?create=1', '/money?create=1'], ['/settings/money']],
  );
  assert.equal(sections[2]!.items[0]!.label, 'Money settings');
});

test('search hits group by kind with their module look', () => {
  const sections = hitSections(
    [
      { kind: 'expense', title: 'Corner Cafe', detail: '৳450', href: '/money?focus=3' },
      { kind: 'task', title: 'Pay rent', detail: null, href: '/tasks?task=1' },
    ],
    modules,
  );
  assert.deepEqual(
    sections.map((section) => section.label),
    ['Tasks', 'Money'],
  );
  assert.equal(sections[0]!.items[0]!.hue, 'blue');
  assert.equal(sections[0]!.items[0]!.detail, undefined);
});
