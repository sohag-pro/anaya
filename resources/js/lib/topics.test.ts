import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Topics, throttle } from './topics.ts';

test('a channel opens with the first listener and closes with the last', () => {
  const log: string[] = [];
  const topics = new Topics(
    (topic) => log.push(`open ${topic}`),
    (topic) => log.push(`close ${topic}`),
  );
  let heard = 0;
  const one = topics.add('money', () => heard++);
  const two = topics.add('money', () => heard++);
  topics.fire('money');
  assert.equal(heard, 2);
  one();
  one();
  assert.deepEqual(log, ['open money']);
  two();
  assert.deepEqual(log, ['open money', 'close money']);
  assert.deepEqual(topics.active(), []);
});

test('a burst runs once at once and once at the end', async () => {
  let runs = 0;
  const go = throttle(() => runs++, 20);
  go();
  go();
  go();
  assert.equal(runs, 1);
  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.equal(runs, 2);
});
