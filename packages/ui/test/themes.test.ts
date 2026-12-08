import { describe, expect, test } from 'vitest';
import { emulateMedia, parseColor, resolve } from './css';
import { accents, applySettings, textSizes, type UiSettings } from '../src/settings';

const base: UiSettings = {
  appearance: 'light',
  accent: 'blue',
  textSize: 'default',
  reduceTransparency: false,
  increaseContrast: false,
  reduceMotion: false,
};

function color(token: string): string {
  return resolve(`var(${token})`, 'background-color');
}
function size(value: string, read: 'font-size' | 'line-height' = 'font-size'): string {
  return resolve(value, 'font', read);
}

describe('accent', () => {
  for (const accent of accents) {
    test(accent, () => {
      applySettings({ ...base, accent });
      const hue = accent === 'graphite' ? 'gray' : accent;
      expect(color('--accent')).toBe(color(`--hue-${hue}`));
      expect(color('--accent-ink')).toBe(color(`--ink-${hue}`));
      expect(color('--accent-solid')).toBe(color(`--solid-${hue}`));
      expect(color('--accent-tint')).toBe(color(`--tint-${hue}`));
      expect(color('--accent-on')).toBe(accent === 'yellow' ? 'rgb(0, 0, 0)' : 'rgb(255, 255, 255)');
    });
  }
});

describe('appearance', () => {
  test('light and dark ignore the system', async () => {
    await emulateMedia({ 'prefers-color-scheme': 'dark' });
    applySettings({ ...base, appearance: 'light' });
    expect(color('--text-primary')).toBe('rgb(0, 0, 0)');
    applySettings({ ...base, appearance: 'dark' });
    expect(color('--text-primary')).toBe('rgb(255, 255, 255)');
  });

  test('system follows the device', async () => {
    applySettings({ ...base, appearance: 'system' });
    await emulateMedia({ 'prefers-color-scheme': 'dark' });
    expect(color('--text-primary')).toBe('rgb(255, 255, 255)');
    await emulateMedia({ 'prefers-color-scheme': 'light' });
    expect(color('--text-primary')).toBe('rgb(0, 0, 0)');
  });

  test('the meta is reused, not duplicated', () => {
    applySettings({ ...base, appearance: 'dark' });
    applySettings({ ...base, appearance: 'system' });
    const metas = document.querySelectorAll('meta[name="color-scheme"]');
    expect(metas).toHaveLength(1);
    expect(metas[0]!.getAttribute('content')).toBe('light dark');
  });
});

describe('settings attributes', () => {
  test('defaults leave no attributes', () => {
    applySettings({ ...base, accent: 'red', textSize: 'larger', reduceMotion: true });
    applySettings(base);
    const root = document.documentElement;
    for (const name of ['data-accent', 'data-text-size', 'data-transparency', 'data-contrast', 'data-motion']) {
      expect(root.hasAttribute(name), name).toBe(false);
    }
  });
});

describe('text size', () => {
  const expected: Record<(typeof textSizes)[number], [string, string]> = {
    smaller: ['15px', '12.1875px'],
    default: ['16px', '13px'],
    larger: ['18px', '14.625px'],
    largest: ['20px', '16.25px'],
  };
  for (const textSize of textSizes) {
    test(textSize, () => {
      applySettings({ ...base, textSize });
      expect(getComputedStyle(document.documentElement).fontSize).toBe(expected[textSize][0]);
      expect(size('var(--type-body)')).toBe(expected[textSize][1]);
      expect(resolve('var(--hit-min)', 'block-size')).toBe('24px');
    });
  }
});

const materials = ['--material-clear', '--material-regular', '--material-thick', '--material-filter', '--material-filter-thick'];

function materialValues(): string[] {
  return [
    ...['--material-clear', '--material-regular', '--material-thick'].map(color),
    ...['--material-filter', '--material-filter-thick'].map((t) => resolve(`var(${t})`, 'backdrop-filter')),
  ];
}

describe('reduce transparency', () => {
  test('the setting and the system preference match', async () => {
    applySettings({ ...base, reduceTransparency: true });
    const bySetting = materialValues();
    expect(color('--material-regular')).toBe('rgba(255, 255, 255, 0.97)');
    expect(resolve('var(--material-filter)', 'backdrop-filter')).toBe('none');
    applySettings(base);
    await emulateMedia({ 'prefers-reduced-transparency': 'reduce' });
    expect(color('--material-regular')).toBe('rgba(255, 255, 255, 0.97)');
    expect(resolve('var(--material-filter)', 'backdrop-filter')).toBe('none');
    expect(materialValues()).toEqual(bySetting);
    expect(bySetting).toHaveLength(materials.length);
  });
});

describe('increase contrast', () => {
  const tokens = ['--text-secondary', '--separator', '--hairline', '--field-border'];
  function values(): string[] {
    return [...tokens.map(color), ...materialValues()];
  }

  for (const appearance of ['light', 'dark'] as const) {
    test(`the setting and the system preference match in ${appearance}`, async () => {
      applySettings({ ...base, appearance, increaseContrast: true });
      const bySetting = values();
      expect(parseColor(color('--text-secondary')).a).toBe(1);
      expect(parseColor(color('--material-regular')).a).toBeCloseTo(0.97);
      expect(resolve('var(--material-filter)', 'backdrop-filter')).toBe('none');
      applySettings({ ...base, appearance });
      await emulateMedia({ 'prefers-contrast': 'more' });
      expect(values()).toEqual(bySetting);
    });
  }
});

describe('reduce motion', () => {
  function motion(): [string, string] {
    return [
      resolve('var(--press-scale)', 'opacity'),
      resolve('var(--duration-base)', 'transition-duration'),
    ];
  }

  test('the setting and the system preference match', async () => {
    expect(motion()).toEqual(['0.97', '0.24s']);
    applySettings({ ...base, reduceMotion: true });
    expect(motion()).toEqual(['1', '0.15s']);
    expect(resolve('var(--duration-slow)', 'transition-duration')).toBe('0.15s');
    applySettings(base);
    await emulateMedia({ 'prefers-reduced-motion': 'reduce' });
    expect(motion()).toEqual(['1', '0.15s']);
  });
});
