import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { createLiveRegion, type AnnounceFn, type LiveRegion } from '../../live-region';
import { ShellReactContext, type ShellContext, type ShellDensity } from './shell-context';

export const appShellOptions = {
  density: ['regular', 'compact'],
} as const;

/** `medium` is reachable only via `auto`. */
export type AppShellDensity = (typeof appShellOptions.density)[number];

export interface AppShellProps {
  /** `auto` (the default) follows the size class of the viewport. */
  density?: AppShellDensity | 'auto';
  sidebar?: ReactNode;
  toolbar?: ReactNode;
  tabBar?: ReactNode;
  children: ReactNode;
}

let mounted = 0;

function readAutoDensity(root: HTMLElement): ShellDensity {
  const value = getComputedStyle(root).getPropertyValue('--_auto-density').trim();
  return value === 'compact' || value === 'medium' ? value : 'regular';
}

export function AppShell({ density = 'auto', sidebar, toolbar, tabBar, children }: AppShellProps) {
  const rootRef = useRef<HTMLDivElement>(null);
  const regionRef = useRef<LiveRegion | null>(null);
  // Child effects run before this one, so an announcement made on mount waits here for the region.
  const queueRef = useRef<[string, string | undefined][]>([]);
  const [autoDensity, setAutoDensity] = useState<ShellDensity>('regular');
  const [overlayPopover, setOverlayPopover] = useState<HTMLElement | null>(null);
  const [overlayModal, setOverlayModal] = useState<HTMLElement | null>(null);
  const [scrollRoot, setScrollRoot] = useState<HTMLElement | null>(null);
  const densityComputed: ShellDensity = density === 'auto' ? autoDensity : density;

  // The density comes from the size class that the stylesheet names, so the breakpoints live in one file.
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root || density !== 'auto') return;
    const update = () => setAutoDensity(readAutoDensity(root));
    update();
    const observer = new ResizeObserver(update);
    observer.observe(root);
    return () => observer.disconnect();
  }, [density]);

  // Two shells would fight over the root attributes and the overlay hosts.
  useEffect(() => {
    mounted += 1;
    if (mounted > 1) console.error('AppShell: more than one AppShell is mounted. A page has exactly one.');
    return () => {
      mounted -= 1;
    };
  }, []);

  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const region = createLiveRegion(root);
    regionRef.current = region;
    for (const [message, source] of queueRef.current.splice(0)) region.announce(message, source);
    return () => {
      region.destroy();
      regionRef.current = null;
    };
  }, []);

  // One scroll listener per shell, read once per frame. ScrollEdge reads the numbers by inheritance.
  useEffect(() => {
    const root = rootRef.current;
    const scroller = scrollRoot;
    if (!root || !scroller) return;
    let frame = 0;
    const publish = () => {
      frame = 0;
      root.style.setProperty('--scroll-top', String(scroller.scrollTop));
      root.style.setProperty('--scroll-left', String(scroller.scrollLeft));
      root.style.setProperty('--scroll-width', String(scroller.scrollWidth));
      root.style.setProperty('--scroll-height', String(scroller.scrollHeight));
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(publish);
    };
    publish();
    scroller.addEventListener('scroll', schedule, { passive: true });
    const observer = new ResizeObserver(schedule);
    observer.observe(scroller);
    if (scroller.firstElementChild) observer.observe(scroller.firstElementChild);
    return () => {
      cancelAnimationFrame(frame);
      scroller.removeEventListener('scroll', schedule);
      observer.disconnect();
    };
  }, [scrollRoot]);

  // The part of the layout viewport that the on-screen keyboard covers. The tab bar rides above it.
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const update = () => {
      const viewport = window.visualViewport;
      const covered = viewport ? Math.max(0, window.innerHeight - viewport.height - viewport.offsetTop) : 0;
      root.style.setProperty('--_keyboard-inset', `${covered}px`);
    };
    update();
    const viewport = window.visualViewport;
    viewport?.addEventListener('resize', update);
    viewport?.addEventListener('scroll', update);
    // A replaced visualViewport (a test stub, say) announces itself through the window.
    window.addEventListener('resize', update);
    return () => {
      viewport?.removeEventListener('resize', update);
      viewport?.removeEventListener('scroll', update);
      window.removeEventListener('resize', update);
    };
  }, []);

  const live = useCallback<AnnounceFn>((message, source) => {
    if (regionRef.current) regionRef.current.announce(message, source);
    else queueRef.current.push([message, source]);
  }, []);

  const value = useMemo<ShellContext>(
    () => ({ densityComputed, overlayPopover, overlayModal, scrollRoot, live }),
    [densityComputed, overlayPopover, overlayModal, scrollRoot, live],
  );

  return (
    <ShellReactContext.Provider value={value}>
      <div ref={rootRef} className="a-app-shell" data-density={densityComputed}>
        <div className="a-app-shell-scroll" ref={setScrollRoot}>
          <main className="a-app-shell-content">{children}</main>
        </div>
        {sidebar && <div className="a-app-shell-sidebar">{sidebar}</div>}
        {toolbar && <div className="a-app-shell-toolbar">{toolbar}</div>}
        {tabBar && <div className="a-app-shell-tab-bar">{tabBar}</div>}
        <div ref={setOverlayPopover} data-anaya-overlay="popover" />
        <div ref={setOverlayModal} data-anaya-overlay="modal" />
      </div>
    </ShellReactContext.Provider>
  );
}

AppShell.options = {};
