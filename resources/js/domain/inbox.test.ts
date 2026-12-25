import { test } from 'node:test';
import assert from 'node:assert/strict';
import { groupChoices, itemLine, itemSymbol, quickOptions } from './inbox.ts';

test('the filter shows groups with items and the one picked', () => {
  const choices = groupChoices({ questions: 2, approvals: 0, reviews: 1 }, 3, 'failed');
  assert.deepEqual(
    choices.map((choice) => choice.label),
    ['Everything 3', 'Questions 2', 'Failed 0', 'Reviews 1'],
  );
});

test('an item line joins what it has', () => {
  assert.equal(
    itemLine({ campaign: 'C-4', issue: '#12 Add search', repo: 'example-org/example-app' }),
    'C-4 · #12 Add search · example-org/example-app',
  );
  assert.equal(itemLine({ campaign: null, issue: null, repo: 'example-org/example-app' }), 'example-org/example-app');
});

test('reviews wear the reviews icon', () => {
  assert.deepEqual(itemSymbol({ group: 'reviews' }), { icon: 'reviews', hue: 'orange' });
  assert.equal(itemSymbol({ group: 'failed' }).hue, 'red');
});

test('options asking for words are left to the campaign page', () => {
  const options = [
    { id: 'proceed', label: 'Proceed', destructive: false },
    { id: 'other', label: 'Something else', text: 10, destructive: false },
  ];
  assert.deepEqual(
    quickOptions({ options }).map((option) => option.id),
    ['proceed'],
  );
});
