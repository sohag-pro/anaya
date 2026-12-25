import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isApple, shortcutFor, shortcutLabel } from './shortcuts.ts';

const press = (key: string, held: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...held,
});

test('command K opens the palette on Apple devices and Ctrl K elsewhere', () => {
  assert.equal(shortcutFor(press('k', { metaKey: true }), true), 'palette');
  assert.equal(shortcutFor(press('K', { ctrlKey: true }), false), 'palette');
  assert.equal(shortcutFor(press('k', { ctrlKey: true }), true), null);
  assert.equal(shortcutFor(press('k'), true), null);
  assert.equal(shortcutFor(press('k', { metaKey: true, shiftKey: true }), true), null);
});

test('labels follow the device', () => {
  assert.equal(isApple('MacIntel'), true);
  assert.equal(isApple('Win32'), false);
  assert.equal(shortcutLabel('palette', true), '⌘K');
  assert.equal(shortcutLabel('palette', false), 'Ctrl+K');
});
