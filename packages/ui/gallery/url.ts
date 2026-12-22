import { accents, textSizes, type Accent, type Appearance, type TextSize, type UiSettings } from '@anaya/ui';
import type { ScreenViewport } from '@anaya/ui/gallery';
import { entries } from './entries';
import { screens } from './screens';

export interface GalleryState extends UiSettings {
  component: string;
  frame: 'regular' | 'compact';
  embed: boolean;
  /** The screen on show, or an empty string when a component is. */
  screen: string;
  /** `compact` with a screen renders that screen alone, for the phone frame. */
  viewport: ScreenViewport;
}

const appearances: readonly Appearance[] = ['system', 'light', 'dark'];

function pick<T extends string>(value: string | null, allowed: readonly T[], fallback: T): T {
  return allowed.find((item) => item === value) ?? fallback;
}

export function readState(search: string): GalleryState {
  const params = new URLSearchParams(search);
  const names = entries.map((entry) => entry.name);
  return {
    component: pick(params.get('component'), names, names[0] ?? ''),
    appearance: pick<Appearance>(params.get('appearance'), appearances, 'system'),
    accent: pick<Accent>(params.get('accent'), accents, 'blue'),
    textSize: pick<TextSize>(params.get('text'), textSizes, 'default'),
    reduceTransparency: params.get('transparency') === 'reduce',
    increaseContrast: params.get('contrast') === 'more',
    reduceMotion: params.get('motion') === 'reduce',
    frame: params.get('frame') === 'compact' ? 'compact' : 'regular',
    embed: params.get('embed') === '1',
    screen: pick(params.get('screen'), screens.map((screen) => screen.name), ''),
    viewport: params.get('viewport') === 'compact' ? 'compact' : 'regular',
  };
}

/** The query string for a state, with a leading `?`, or an empty string when everything is a default. Defaults stay out. */
export function writeState(state: GalleryState): string {
  const params = new URLSearchParams();
  if (state.component !== entries[0]?.name) params.set('component', state.component);
  if (state.appearance !== 'system') params.set('appearance', state.appearance);
  if (state.accent !== 'blue') params.set('accent', state.accent);
  if (state.textSize !== 'default') params.set('text', state.textSize);
  if (state.reduceTransparency) params.set('transparency', 'reduce');
  if (state.increaseContrast) params.set('contrast', 'more');
  if (state.reduceMotion) params.set('motion', 'reduce');
  if (state.frame !== 'regular') params.set('frame', state.frame);
  if (state.embed) params.set('embed', '1');
  if (state.screen) params.set('screen', state.screen);
  if (state.viewport !== 'regular') params.set('viewport', state.viewport);
  const query = params.toString();
  return query ? `?${query}` : '';
}
