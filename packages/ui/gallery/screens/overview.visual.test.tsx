import { test } from 'vitest';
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
  await page.viewport(viewports[axes.size].width, viewports[axes.size].height);
  const view = await render(overview.render(axes.size));
  await snapshot(view, name);
});
