import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { axesMatrix } from '../../test/a11y';
import { snapshot } from '../../test/screenshot';
import { applySettings } from '@anaya/ui';
import overview from './overview';

const viewports = { regular: { width: 1280, height: 800 }, compact: { width: 390, height: 844 } };

const cases = (['blue', 'purple'] as const).flatMap((accent) =>
  axesMatrix().map((axes) => {
    const flags = `rt${Number(axes.reduceTransparency)}-ic${Number(axes.increaseContrast)}`;
    return [`overview-${axes.size}-${axes.appearance}-${accent}-${flags}`, accent, axes] as const;
  }),
);

test.each(cases)('%s matches its baseline', async (name, accent, axes) => {
  applySettings({ ...axes, accent, textSize: 'default', reduceMotion: false });
  const { width, height } = viewports[axes.size];
  await page.viewport(width, height);
  const view = await render(overview.render(axes.size));
  // The shell scrolls inside itself, so the viewport is grown until the whole page is in one shot.
  const scroller = document.querySelector('.a-app-shell-scroll')!;
  await page.viewport(width, scroller.scrollHeight);
  expect(scroller.scrollHeight, 'the page still scrolls').toBe(scroller.clientHeight);
  await snapshot(view, name);
});
