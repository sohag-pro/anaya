/**
 * Replaces `window.visualViewport` with a stub that is `heightDelta` px shorter than the window, as when the
 * on-screen keyboard opens, and fires `resize` on the stub and the window. Returns a function that puts the
 * real viewport back and fires `resize` again.
 */
export function stubVisualViewport(heightDelta: number): () => void {
  const original = Object.getOwnPropertyDescriptor(window, 'visualViewport');
  const target = new EventTarget();
  const stub = Object.assign(target, {
    height: window.innerHeight - heightDelta,
    width: window.innerWidth,
    offsetTop: 0,
    offsetLeft: 0,
    pageTop: 0,
    pageLeft: 0,
    scale: 1,
  });
  Object.defineProperty(window, 'visualViewport', { configurable: true, value: stub });
  const fire = () => {
    stub.dispatchEvent(new Event('resize'));
    window.dispatchEvent(new Event('resize'));
  };
  fire();
  return () => {
    stub.height = window.innerHeight;
    if (original) Object.defineProperty(window, 'visualViewport', original);
    else Reflect.deleteProperty(window, 'visualViewport');
    fire();
  };
}
