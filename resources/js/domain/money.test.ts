import { test } from 'node:test';
import assert from 'node:assert/strict';
import { amountLine, blocker, budgetLine, changeLine, majorText, parseMajor } from './money.ts';

test('amounts read in BDT, foreign ones with their BDT value', () => {
  assert.equal(
    amountLine({ amount: 125050, currency: 'BDT', amountBdt: 125050, fee: 0, fxSource: 'native' }),
    '৳1,250.50',
  );
  assert.equal(
    amountLine({ amount: 999, currency: 'USD', amountBdt: 121900, fee: 0, fxSource: 'rate' }),
    '$9.99 · ≈ ৳1,219',
  );
  assert.equal(
    amountLine({ amount: 999, currency: 'USD', amountBdt: null, fee: 0, fxSource: 'rate' }),
    '$9.99 · needs a BDT amount',
  );
});

test('the month compares with the same point last month', () => {
  assert.equal(changeLine({ change: 12, previous: 100 }), '12% more than this time last month');
  assert.equal(changeLine({ change: -5, previous: 100 }), '5% less than this time last month');
  assert.equal(changeLine({ change: null, previous: 0 }), 'Nothing logged by now last month');
});

test('budgets say what is left or how far over', () => {
  assert.equal(budgetLine({ spent: 325000, budget: 500000, percent: 65 }), '৳3,250 of ৳5,000 · ৳1,750 left');
  assert.equal(budgetLine({ spent: 1045000, budget: 1000000, percent: 104 }), '৳10,450 of ৳10,000 · ৳450 over');
});

test('a pending expense says what stops a one-tap log', () => {
  assert.equal(blocker({ category: null, kind: 'purchase', possibleDuplicateOf: null }), 'Needs a category');
  assert.equal(
    blocker({ category: { id: 1, name: 'Food', icon: null }, kind: 'purchase', possibleDuplicateOf: 7 }),
    'Looks like #7',
  );
  assert.equal(
    blocker({ category: { id: 1, name: 'Food', icon: null }, kind: 'purchase', possibleDuplicateOf: null }),
    null,
  );
});

test('typed amounts round-trip through minor units', () => {
  assert.equal(parseMajor('1,250.50'), 125050);
  assert.equal(parseMajor('Tk 300'), 30000);
  assert.equal(parseMajor('abc'), null);
  assert.equal(parseMajor('500', 'JPY'), 500);
  assert.equal(majorText(125050), '1250.50');
  assert.equal(majorText(30000), '300');
});
