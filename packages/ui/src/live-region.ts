/** Announces a message through the shell's polite region. `source` names who speaks; each source is throttled on its own. */
export type AnnounceFn = (message: string, source?: string) => void;

export interface LiveRegion {
  announce: AnnounceFn;
  destroy: () => void;
}

const fallbackThrottleMs = 10_000;

/** Reads `--live-throttle` (a time, such as `10000ms` or `10s`) from the element. */
function readThrottle(root: HTMLElement): number {
  const raw = getComputedStyle(root).getPropertyValue('--live-throttle').trim();
  const match = /^([\d.]+)(ms|s)$/.exec(raw);
  if (!match) return fallbackThrottleMs;
  return Number(match[1]) * (match[2] === 's' ? 1000 : 1);
}

interface SourceState {
  last: number;
  pending?: string;
  timer?: ReturnType<typeof setTimeout>;
}

/**
 * Appends one polite, atomic live region to `root`. A source speaks at once the first time, then at most once
 * per `--live-throttle`: messages inside the window replace each other, and the latest one is spoken when the
 * window ends. The host's text is replaced in place, so a screen reader hears one announcement.
 */
export function createLiveRegion(root: HTMLElement): LiveRegion {
  const host = document.createElement('div');
  host.setAttribute('aria-live', 'polite');
  host.setAttribute('aria-atomic', 'true');
  host.setAttribute('role', 'status');
  host.dataset.anayaLive = '';
  host.className = 'a-live-region';
  root.append(host);

  const sources = new Map<string, SourceState>();

  const speak = (state: SourceState, message: string) => {
    state.last = Date.now();
    state.pending = undefined;
    state.timer = undefined;
    host.textContent = message;
  };

  const announce: AnnounceFn = (message, source = 'default') => {
    const throttle = readThrottle(root);
    let state = sources.get(source);
    if (!state) {
      state = { last: Number.NEGATIVE_INFINITY };
      sources.set(source, state);
    }
    const wait = state.last + throttle - Date.now();
    if (wait <= 0) {
      clearTimeout(state.timer);
      speak(state, message);
      return;
    }
    state.pending = message;
    if (state.timer === undefined) {
      const current = state;
      state.timer = setTimeout(() => {
        if (current.pending !== undefined) speak(current, current.pending);
      }, wait);
    }
  };

  const destroy = () => {
    for (const state of sources.values()) clearTimeout(state.timer);
    sources.clear();
    host.remove();
  };

  return { announce, destroy };
}
