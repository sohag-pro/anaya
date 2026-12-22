import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { applySettings } from '../../settings';
import { Button } from '../Button/Button';
import { Card } from './Card';
import { CardHeader } from './CardHeader';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

function largestText() {
  applySettings({
    appearance: 'light',
    accent: 'blue',
    textSize: 'largest',
    reduceTransparency: false,
    increaseContrast: false,
    reduceMotion: false,
  });
}

test('a card is a regular surface with the card radius and padding', async () => {
  await page.viewport(1280, 800);
  await render(<Card>Body</Card>);
  const el = find('.a-card');
  const style = getComputedStyle(el);
  expect(el.tagName).toBe('SECTION');
  expect(el.classList.contains('a-surface')).toBe(true);
  expect(el.dataset.material).toBe('regular');
  expect(style.backgroundColor).toBe(resolve('var(--material-regular)', 'background-color'));
  expect(style.borderRadius).toBe('22px');
  expect(style.padding).toBe('14px');
  expect(Card.options).toEqual({});
});

test('on a compact screen the card radius is 26px', async () => {
  await page.viewport(390, 844);
  await render(<Card>Body</Card>);
  expect(getComputedStyle(find('.a-card')).borderRadius).toBe('26px');
});

test('the card can render as an article or a div', async () => {
  await render(<Card as="article">Body</Card>);
  expect(find('.a-card').tagName).toBe('ARTICLE');
});

test('a child of the card follows the concentric rule', async () => {
  await page.viewport(1280, 800);
  await render(
    <Card>
      <div data-probe style={{ borderRadius: 'var(--radius-inset)' }} />
    </Card>,
  );
  expect(getComputedStyle(find('[data-probe]')).borderRadius).toBe('8px');
  await page.viewport(390, 844);
  expect(getComputedStyle(find('[data-probe]')).borderRadius).toBe('12px');
});

test('a card with a header is a region named by the title', async () => {
  const view = await render(
    <Card>
      <CardHeader title="Needs you" />
    </Card>,
  );
  await expect.element(view.getByRole('region', { name: 'Needs you' })).toBe(find('.a-card'));
});

test('a div card with a header is still a named region and passes axe', async () => {
  const view = await render(
    <Card as="div">
      <CardHeader title="Needs you" />
    </Card>,
  );
  await expect.element(view.getByRole('region', { name: 'Needs you' })).toBe(find('.a-card'));
  await expectNoAxeViolations(view.container);
});

test('a section card carries no explicit role', async () => {
  await render(
    <Card>
      <CardHeader title="Needs you" />
    </Card>,
  );
  expect(find('.a-card').hasAttribute('role')).toBe(false);
});

test('a subtitle of 0 renders nothing', async () => {
  await render(
    <Card>
      <CardHeader title="Needs you" subtitle={0} />
    </Card>,
  );
  expect(document.querySelector('.a-card-header-subtitle')).toBeNull();
});

test('nested cards give each header its own title id', async () => {
  await render(
    <Card>
      <CardHeader title="Outer" />
      <Card>
        <CardHeader title="Inner" />
      </Card>
    </Card>,
  );
  const ids = [...document.querySelectorAll('h2')].map((h) => h.id);
  expect(ids).toHaveLength(2);
  expect(new Set(ids).size).toBe(2);
  expect(ids.every((id) => id !== '')).toBe(true);
});

test('a header outside a card still gets a unique id', async () => {
  await render(
    <div>
      <CardHeader title="One" />
      <CardHeader title="Two" />
    </div>,
  );
  const ids = [...document.querySelectorAll('h2')].map((h) => h.id);
  expect(new Set(ids).size).toBe(2);
});

test('a card without a header has no label', async () => {
  await render(<Card>Body</Card>);
  expect(find('.a-card').hasAttribute('aria-labelledby')).toBe(false);
});

test('a header renders the title, subtitle and actions in their parts', async () => {
  await render(
    <Card>
      <CardHeader title="Needs you" subtitle="3 decisions are waiting" actions={<Button>Show all</Button>} level={3} />
    </Card>,
  );
  const title = find('.a-card-header > .a-card-header-text > h3.a-card-header-title');
  expect(title.textContent).toBe('Needs you');
  expect(title.id).toBe(find('.a-card').getAttribute('aria-labelledby'));
  expect(find('.a-card-header-text > p.a-card-header-subtitle').textContent).toBe('3 decisions are waiting');
  expect(find('.a-card-header > .a-card-header-actions button')).toBeTruthy();
});

test('the title is 13px at weight 600, and 17px on a compact screen', async () => {
  await page.viewport(1280, 800);
  await render(
    <Card>
      <CardHeader title="Needs you" subtitle="3 decisions are waiting" />
    </Card>,
  );
  const style = getComputedStyle(find('.a-card-header-title'));
  expect(style.fontSize).toBe('13px');
  expect(style.fontWeight).toBe('600');
  expect(getComputedStyle(find('.a-card-header-subtitle')).fontSize).toBe('12px');
  await page.viewport(390, 844);
  expect(getComputedStyle(find('.a-card-header-title')).fontSize).toBe('17px');
});

test('at the largest text size a long title wraps and the card keeps its width', async () => {
  largestText();
  await render(
    <div style={{ inlineSize: '320px' }}>
      <Card>
        <CardHeader title="Review the quarterly budget with the team" actions={<Button>Show all</Button>} />
      </Card>
    </div>,
  );
  const card = find('.a-card');
  const title = find('.a-card-header-title');
  const lineHeight = parseFloat(getComputedStyle(title).lineHeight);
  expect(title.getBoundingClientRect().height).toBeGreaterThan(lineHeight * 1.5);
  expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
});

test('a long unbroken title does not widen the card', async () => {
  await render(
    <div style={{ inlineSize: '320px' }}>
      <Card>
        <CardHeader title={'Donaudampfschifffahrt'.repeat(6)} subtitle={'x'.repeat(120)} />
      </Card>
    </div>,
  );
  const card = find('.a-card');
  expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
  expect(card.getBoundingClientRect().width).toBe(320);
});

test('a long action label wraps below the title and is cut with an ellipsis', async () => {
  await render(
    <div style={{ inlineSize: '320px' }}>
      <Card>
        <CardHeader title="Needs you" actions={<Button>Approve and start the weekly review of every open task</Button>} />
      </Card>
    </div>,
  );
  const card = find('.a-card');
  expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
  const title = find('.a-card-header-title').getBoundingClientRect();
  const actions = find('.a-card-header-actions').getBoundingClientRect();
  expect(title.width).toBeGreaterThan(0);
  expect(actions.top).toBeGreaterThanOrEqual(title.bottom);
  const label = find('.a-button-label');
  expect(getComputedStyle(label).textOverflow).toBe('ellipsis');
  expect(label.scrollWidth).toBeGreaterThan(label.clientWidth);
});

test('two short actions wrap below the title in a 280px card at the largest text size', async () => {
  largestText();
  await render(
    <div style={{ inlineSize: '280px' }}>
      <Card>
        <CardHeader
          title="Needs you"
          actions={
            <>
              <Button variant="plain">Later</Button>
              <Button>Approve</Button>
            </>
          }
        />
      </Card>
    </div>,
  );
  const card = find('.a-card');
  expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
  const title = find('.a-card-header-title').getBoundingClientRect();
  const actions = find('.a-card-header-actions').getBoundingClientRect();
  expect(actions.top).toBeGreaterThanOrEqual(title.bottom);
});

test('two short actions wrap below the title on a phone at the largest text size', async () => {
  await page.viewport(390, 844);
  largestText();
  await render(
    <Card>
      <CardHeader
        title="Needs you"
        actions={
          <>
            <Button variant="plain">Later</Button>
            <Button>Approve</Button>
          </>
        }
      />
    </Card>,
  );
  const card = find('.a-card');
  expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
  const title = find('.a-card-header-title').getBoundingClientRect();
  const actions = find('.a-card-header-actions').getBoundingClientRect();
  expect(actions.top).toBeGreaterThanOrEqual(title.bottom);
});

test('in right-to-left text the actions sit left of the heading', async () => {
  await render(
    <div dir="rtl">
      <Card>
        <CardHeader title="Needs you" actions={<Button>Show all</Button>} />
      </Card>
    </div>,
  );
  const actions = find('.a-card-header-actions').getBoundingClientRect();
  const text = find('.a-card-header-text').getBoundingClientRect();
  expect(actions.right).toBeLessThanOrEqual(text.left);
});

test('a card with a header passes axe', async () => {
  const view = await render(
    <Card>
      <CardHeader title="Needs you" subtitle="3 decisions are waiting" actions={<Button>Show all</Button>} />
      <p>Two invoices and one calendar change need a decision.</p>
    </Card>,
  );
  await expectNoAxeViolations(view.container);
});
