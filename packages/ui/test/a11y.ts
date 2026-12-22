import axe from 'axe-core';
import type { ReactNode } from 'react';
import { page } from 'vitest/browser';
import { render as renderReact, type RenderResult } from 'vitest-browser-react';
import { applySettings, type Appearance, type UiSettings } from '../src/settings';

/** Fails with a readable list when axe finds violations. The region rule is off because tests render outside landmarks. */
export async function expectNoAxeViolations(root: Element): Promise<void> {
  const results = await axe.run(root, { rules: { region: { enabled: false } } });
  if (results.violations.length > 0) {
    const lines = results.violations.map(
      (v) => `${v.id}: ${v.help}\n${v.nodes.map((n) => `  ${n.target.join(' ')}`).join('\n')}`,
    );
    throw new Error(`axe found ${results.violations.length} violation(s):\n${lines.join('\n')}`);
  }
}

/** One point in the settings matrix: the three that change what the page looks like, plus the size class. */
export interface Axes {
  appearance: Extract<Appearance, 'light' | 'dark'>;
  reduceTransparency: boolean;
  increaseContrast: boolean;
  size: 'regular' | 'compact';
}

export const appearances = ['light', 'dark'] as const;
const flags = [false, true] as const;
export const sizes = ['regular', 'compact'] as const;

/** Every combination of appearance, reduce transparency, increase contrast and size: 2 × 2 × 2 × 2 = 16. */
export function axesMatrix(): Axes[] {
  return appearances.flatMap((appearance) =>
    flags.flatMap((reduceTransparency) =>
      flags.flatMap((increaseContrast) => sizes.map((size) => ({ appearance, reduceTransparency, increaseContrast, size }))),
    ),
  );
}

export function describeAxes(axes: Axes): string {
  return `${axes.appearance}, ${axes.reduceTransparency ? 'reduce transparency' : 'clear'}, ${axes.increaseContrast ? 'increase contrast' : 'standard contrast'}, ${axes.size}`;
}

const phone = { width: 390, height: 844 } as const;
const desktop = { width: 1280, height: 800 } as const;

/**
 * Runs `check` once for every combination of the settings axes. It applies the settings and the viewport
 * (the compact iframe is a 390 px viewport), hands `check` a `render` that mounts the entry's page under them,
 * and unmounts it afterwards. A failure names the combination.
 */
export async function axeOverAxes(
  _entry: { name: string },
  check: (render: (ui: ReactNode) => Promise<RenderResult>) => Promise<void>,
  matrix: readonly Axes[] = axesMatrix(),
): Promise<number> {
  const base: UiSettings = { appearance: 'light', accent: 'blue', textSize: 'default', reduceTransparency: false, increaseContrast: false, reduceMotion: false };
  let count = 0;
  for (const axes of matrix) {
    applySettings({ ...base, appearance: axes.appearance, reduceTransparency: axes.reduceTransparency, increaseContrast: axes.increaseContrast });
    const viewport = axes.size === 'compact' ? phone : desktop;
    await page.viewport(viewport.width, viewport.height);
    let view: RenderResult | undefined;
    try {
      await check(async (ui) => (view = await renderReact(ui)));
    } catch (error) {
      throw new Error(`${_entry.name} under ${describeAxes(axes)}: ${error instanceof Error ? error.message : String(error)}`, { cause: error });
    } finally {
      await view?.unmount();
    }
    count += 1;
  }
  await page.viewport(desktop.width, desktop.height);
  return count;
}
