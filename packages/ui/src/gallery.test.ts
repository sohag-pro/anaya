import { expect, test } from 'vitest';
import { combinations, comboKey } from './gallery';

test('combinations is the cartesian product, first key slowest', () => {
  expect(combinations({ variant: ['a', 'b'], size: ['s', 'm'] } as const)).toEqual([
    { variant: 'a', size: 's' }, { variant: 'a', size: 'm' },
    { variant: 'b', size: 's' }, { variant: 'b', size: 'm' },
  ]);
  expect(combinations({})).toEqual([{}]);
});
test('comboKey sorts keys', () => {
  expect(comboKey({ variant: 'primary', size: 'md' })).toBe('size=md,variant=primary');
  expect(comboKey({})).toBe('');
});
