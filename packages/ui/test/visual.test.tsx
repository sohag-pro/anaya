import { test } from 'vitest';
import { render } from 'vitest-browser-react';
import { combinations } from '@anaya/ui/gallery';
import { entries } from '../gallery/entries';
import { snapshot } from './screenshot';

// One baseline per gallery entry, at its first combination and the default settings. The frame has a
// fixed width, so a small component is not lost in the 0.1 % allowance, and padded, so rings and shadows
// are not cut off.
test.each(entries.map((entry) => [entry.name, entry] as const))('%s matches its baseline', async (name, entry) => {
  const view = await render(<div style={{ width: 600, padding: 16 }}>{entry.render(combinations(entry.options)[0]!)}</div>);
  await snapshot(view, `${name}-default`);
});
