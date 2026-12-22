import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Icon } from '../../icons/Icon';
import { Card } from '../Card/Card';
import { Symbol } from '../Symbol/Symbol';
import { List } from './List';
import { ListRow } from './ListRow';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const items = () => [...document.querySelectorAll<HTMLElement>('.a-list-item')];

test('three rows have two hairlines between them in the separator color', async () => {
  await page.viewport(1280, 800);
  await render(
    <Card>
      <List>
        <ListRow title="One" />
        <ListRow title="Two" />
        <ListRow title="Three" />
      </List>
    </Card>,
  );
  const list = find('ul.a-list');
  expect(list.getAttribute('role')).toBe('list');
  expect(list.dataset.dividers).toBe('hairline');
  const widths = items().map((li) => getComputedStyle(li).borderTopWidth);
  expect(widths).toEqual(['0px', '1px', '1px']);
  expect(getComputedStyle(items()[1]!).borderTopColor).toBe(resolve('var(--separator)', 'border-top-color'));
  // Concentric with the card: the list takes the inset radius, which is smaller than the card's 22px
  const radius = Number.parseFloat(getComputedStyle(list).borderTopLeftRadius);
  expect(radius).toBeGreaterThan(0);
  expect(radius).toBeLessThan(22);
});

test('dividers none draws no hairline', async () => {
  await render(
    <List dividers="none">
      <ListRow title="One" />
      <ListRow title="Two" />
    </List>,
  );
  expect(items().map((li) => getComputedStyle(li).borderTopWidth)).toEqual(['0px', '0px']);
});

test('a row with onPress is a button and Enter triggers it', async () => {
  const onPress = vi.fn();
  await render(
    <List>
      <ListRow title="Open" onPress={onPress} />
      <ListRow title="Static" />
    </List>,
  );
  const button = find('button.a-list-row');
  expect(button.hasAttribute('data-interactive')).toBe(true);
  expect(document.querySelectorAll('button')).toHaveLength(1);
  expect(find('li:last-child .a-list-row').tagName).toBe('DIV');
  button.focus();
  await userEvent.keyboard('{Enter}');
  expect(onPress).toHaveBeenCalledTimes(1);
});

test('the leading slot holds a Symbol and the trailing slot a chevron', async () => {
  await render(
    <List>
      <ListRow
        leading={<Symbol icon="check-circle" hue="green" />}
        title="Title"
        subtitle="Sub"
        trailing={<Icon name="chevron-right" />}
      />
    </List>,
  );
  expect(find('.a-list-row-leading .a-symbol')).not.toBeNull();
  expect(find('.a-list-row-trailing svg use').getAttribute('href')).toMatch(/#chevron-right$/);
  expect(find('.a-list-row-subtitle').textContent).toBe('Sub');
});

test('every row is at least 44px tall, interactive or not', async () => {
  await page.viewport(390, 800);
  await render(
    <List>
      <ListRow title="Open" onPress={() => undefined} />
      <ListRow title="Static" />
    </List>,
  );
  for (const row of document.querySelectorAll('.a-list-row')) {
    expect(row.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
  }
});

test('axe finds no violations with and without interactive rows', async () => {
  const view = await render(
    <List>
      <ListRow title="One" subtitle="Sub" />
      <ListRow title="Two" />
    </List>,
  );
  await expectNoAxeViolations(view.container);
  await view.rerender(
    <List>
      <ListRow title="One" onPress={() => undefined} />
      <ListRow title="Two" subtitle="Sub" trailing={<Icon name="chevron-right" />} onPress={() => undefined} />
    </List>,
  );
  await expectNoAxeViolations(view.container);
});
