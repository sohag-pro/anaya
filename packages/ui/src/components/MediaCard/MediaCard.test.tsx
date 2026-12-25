import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import lake from '../../../gallery/assets/lake.svg?url';
import { axeOverAxes, expectNoAxeViolations } from '../../../test/a11y';
import { countBlurredSurfaces } from '../../../test/blur-budget';
import { resolve } from '../../../test/css';
import { Grid } from '../../layout/Grid';
import { RouterProvider } from '../../router';
import { Badge } from '../Badge/Badge';
import { StatusLabel } from '../StatusLabel/StatusLabel';
import { Symbol } from '../Symbol/Symbol';
import { MediaCard, type MediaCardProps } from './MediaCard';

function find<T extends HTMLElement = HTMLElement>(selector: string, root: ParentNode = document): T {
  const el = root.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const photo: MediaCardProps = {
  href: '/notes/lake',
  title: 'Lake at dawn, from the north shore',
  subtitle: 'Photo',
  meta: '12 Mar · 2.4 MB',
  image: { src: lake, alt: 'A mountain lake under an early sky' },
  status: <Badge label="photos">4</Badge>,
};
const manual: MediaCardProps = {
  href: '/notes/manual',
  title: 'Bike repair manual',
  subtitle: 'PDF',
  symbol: <Symbol icon="file-text" hue="orange" size="xl" />,
  excerpt: 'Never shown: the symbol wins.',
  status: <StatusLabel label="Reading" tone="info" />,
};
const idea: MediaCardProps = {
  href: '/notes/ideas',
  title: 'Ideas for the garden, spring and summer, before the rains come back, and a long tail that will not fit',
  excerpt: 'One\nTwo\nThree\nFour\nFive\nSix\nSeven\nEight\nNine',
};

const cards = (stacked = false) => (
  <Grid min="sm">
    <MediaCard {...photo} stacked={stacked} />
    <MediaCard {...manual} />
    <MediaCard {...idea} />
    <MediaCard href="/notes/empty" title="Untitled" />
  </Grid>
);

test('the card is one link whose name starts with the title, then the subtitle, meta, image and status', async () => {
  const view = await render(<MediaCard {...photo} />);
  const links = document.querySelectorAll('a');
  expect(links).toHaveLength(1);
  expect(links[0]!.getAttribute('href')).toBe('/notes/lake');
  await expect
    .element(view.getByRole('link'))
    .toHaveAccessibleName('Lake at dawn, from the north shore Photo 12 Mar · 2.4 MB A mountain lake under an early sky 4 photos');
  const media = find('.a-media-card-media').getBoundingClientRect();
  expect(media.bottom).toBeLessThanOrEqual(find('.a-media-card-title').getBoundingClientRect().top);
});

test('an excerpt is a preview only and stays out of the name', async () => {
  const view = await render(<MediaCard {...idea} />);
  await expect.element(view.getByRole('link')).toHaveAccessibleName(idea.title);
});

test('pressing the card navigates through the RouterProvider', async () => {
  const navigate = vi.fn();
  const view = await render(
    <RouterProvider navigate={navigate}>
      <MediaCard {...photo} />
    </RouterProvider>,
  );
  await view.getByRole('link').click();
  expect(navigate).toHaveBeenCalledWith('/notes/lake', undefined);
});

test('an image fills the top, cover-cropped at the token aspect ratio, with its alt text', async () => {
  await page.viewport(1280, 800);
  await render(cards());
  const img = find<HTMLImageElement>('.a-media-card-image');
  expect(img.alt).toBe('A mountain lake under an early sky');
  expect(getComputedStyle(img).objectFit).toBe('cover');
  const media = find('.a-media-card-media').getBoundingClientRect();
  expect(media.width / media.height).toBeCloseTo(4 / 3, 1);
  expect(getComputedStyle(find('.a-media-card-media')).aspectRatio).toBe('4 / 3');
});

test('without an image the quiet panel shows the symbol, else the excerpt clamped, else nothing', async () => {
  await render(cards());
  const [, withSymbol, withExcerpt, empty] = [...document.querySelectorAll<HTMLElement>('.a-media-card-media')];
  expect(withSymbol!.dataset.fill).toBe('panel');
  expect(find('.a-symbol', withSymbol).dataset.hue).toBe('orange');
  expect(withSymbol!.querySelector('.a-media-card-excerpt')).toBeNull();
  const excerpt = find('.a-media-card-excerpt', withExcerpt);
  expect(excerpt.getAttribute('aria-hidden')).toBe('true');
  expect(getComputedStyle(excerpt).webkitLineClamp).toBe('6');
  expect(excerpt.scrollHeight).toBeGreaterThan(excerpt.clientHeight - 1);
  expect(excerpt.getBoundingClientRect().bottom).toBeLessThanOrEqual(withExcerpt!.getBoundingClientRect().bottom + 0.5);
  expect(getComputedStyle(withExcerpt!).backgroundColor).toBe(resolve('var(--fill-quaternary)', 'background-color'));
  expect(empty!.children).toHaveLength(0);
});

test('the title clamps to two lines and the meta is a secondary footnote', async () => {
  await page.viewport(1280, 800);
  await render(cards());
  const title = document.querySelectorAll<HTMLElement>('.a-media-card-title')[2]!;
  const style = getComputedStyle(title);
  expect(style.webkitLineClamp).toBe('2');
  expect(title.getBoundingClientRect().height).toBeLessThanOrEqual(Number.parseFloat(style.lineHeight) * 2 + 1);
  const meta = getComputedStyle(find('.a-media-card-meta'));
  expect(meta.color).toBe(resolve('var(--text-secondary)'));
});

test('the status sits in the top end corner of the top, on an opaque chip', async () => {
  await render(cards());
  const media = find('.a-media-card-media').getBoundingClientRect();
  const status = find('.a-media-card-status').getBoundingClientRect();
  expect(status.top - media.top).toBeLessThan(media.height / 3);
  expect(media.right - status.right).toBeLessThan(media.width / 4);
  expect(getComputedStyle(find('.a-media-card-status')).backgroundColor).toBe(resolve('var(--material-thick-solid)', 'background-color'));
});

test('stacked draws two decorative layers that peek out under the card; single cards draw none', async () => {
  await render(cards(true));
  const [stacked, single] = [...document.querySelectorAll<HTMLElement>('.a-media-card')];
  expect(stacked!.dataset.stacked).toBe('true');
  expect(single!.querySelector('.a-media-card-layer')).toBeNull();
  const layers = [...stacked!.querySelectorAll<HTMLElement>('.a-media-card-layer')];
  expect(layers).toHaveLength(2);
  for (const layer of layers) expect(layer.getAttribute('aria-hidden')).toBe('true');
  const card = find('.a-media-card-link', stacked).getBoundingClientRect();
  const near = stacked!.querySelector('[data-depth="1"]')!.getBoundingClientRect();
  const far = stacked!.querySelector('[data-depth="2"]')!.getBoundingClientRect();
  expect(near.bottom).toBeGreaterThan(card.bottom);
  expect(far.bottom).toBeGreaterThan(near.bottom);
  expect(near.width).toBeLessThan(card.width);
  expect(far.width).toBeLessThan(near.width);
  // Stacked and single cards in one row end on the same line.
  expect(find('.a-media-card-link', single).getBoundingClientRect().bottom).toBeCloseTo(card.bottom, 0);
});

test('cards are solid, not blurred glass, so a long grid stays inside the blur budget', async () => {
  const view = await render(<Grid min="sm">{Array.from({ length: 30 }, (_, i) => <MediaCard key={i} {...idea} href={`/notes/${i}`} />)}</Grid>);
  expect(find('.a-media-card-link').dataset.material).toBe('solid');
  expect(countBlurredSurfaces(view.container)).toBe(0);
});

test('in a Grid of min sm: two columns on a phone, more on a desktop, never wider than the grid', async () => {
  await page.viewport(390, 844);
  const view = await render(cards());
  const tops = () => [...document.querySelectorAll('.a-media-card')].map((el) => Math.round(el.getBoundingClientRect().top));
  const grid = find('.a-grid').getBoundingClientRect();
  expect(tops()[0]).toBe(tops()[1]);
  expect(tops()[2]).toBeGreaterThan(tops()[0]!);
  for (const card of document.querySelectorAll('.a-media-card')) expect(card.getBoundingClientRect().right).toBeLessThanOrEqual(grid.right + 0.5);
  expect(view.container.scrollWidth).toBeLessThanOrEqual(view.container.clientWidth);
  await page.viewport(1280, 800);
  await vi.waitFor(() => expect(new Set(tops()).size).toBe(1));
});

test('Tab focuses the card with a visible ring', async () => {
  await render(<MediaCard {...photo} />);
  await userEvent.tab();
  const link = find('.a-media-card-link');
  await vi.waitFor(() => expect(link.hasAttribute('data-focus-visible')).toBe(true));
  expect(getComputedStyle(link).outlineStyle).not.toBe('none');
});

test('axe finds no violations in light and dark, with reduce transparency and increase contrast, at both sizes', async () => {
  const count = await axeOverAxes({ name: 'MediaCard' }, async (mount) => {
    const view = await mount(cards(true));
    await expectNoAxeViolations(view.container);
  });
  expect(count).toBe(16);
});

test('panels and images share one height, and the excerpt shows no line past its clamp', async () => {
  await page.viewport(1280, 800);
  await render(cards());
  const heights = [...document.querySelectorAll('.a-media-card-media')].map((el) => Math.round(el.getBoundingClientRect().height));
  expect(new Set(heights).size).toBe(1);
  const excerpt = find('.a-media-card-excerpt');
  const panel = excerpt.parentElement!.getBoundingClientRect();
  const padding = Number.parseFloat(getComputedStyle(excerpt.parentElement!).paddingBottom);
  expect(excerpt.getBoundingClientRect().bottom).toBeLessThanOrEqual(panel.bottom - padding + 0.5);
});
