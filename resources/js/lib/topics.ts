// Who listens to which live topic. Kept apart from the socket so it can be tested without one.

export type Listener = () => void;

/** Counts listeners per topic; `onFirst` and `onLast` open and close the topic's channel. */
export class Topics {
  private readonly listeners = new Map<string, Set<Listener>>();
  private readonly onFirst: (topic: string) => void;
  private readonly onLast: (topic: string) => void;

  constructor(onFirst: (topic: string) => void, onLast: (topic: string) => void) {
    this.onFirst = onFirst;
    this.onLast = onLast;
  }

  add(topic: string, listener: Listener): () => void {
    let set = this.listeners.get(topic);
    if (!set) {
      set = new Set();
      this.listeners.set(topic, set);
      this.onFirst(topic);
    }
    set.add(listener);
    return () => {
      const current = this.listeners.get(topic);
      if (!current?.delete(listener) || current.size > 0) return;
      this.listeners.delete(topic);
      this.onLast(topic);
    };
  }

  /** Calls every listener of `topic` once. */
  fire(topic: string): void {
    for (const listener of [...(this.listeners.get(topic) ?? [])]) listener();
  }

  /** Topics with at least one listener, for re-reading every page after a reconnect. */
  active(): string[] {
    return [...this.listeners.keys()];
  }
}

/** Runs `run` at most once per `ms`, and once more at the end of a burst. */
export function throttle(run: () => void, ms: number, now: () => number = Date.now): () => void {
  let last = Number.NEGATIVE_INFINITY;
  let timer: ReturnType<typeof setTimeout> | undefined;
  return () => {
    const wait = last + ms - now();
    if (wait <= 0) {
      last = now();
      run();
      return;
    }
    if (timer) return;
    timer = setTimeout(() => {
      timer = undefined;
      last = now();
      run();
    }, wait);
  };
}
