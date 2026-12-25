// Live updates over Reverb. A topic's `changed` signal carries no data: the page reloads what it
// shows. Without VITE_REVERB_APP_KEY nothing connects, the socket code is never downloaded, and
// pages run as before.

import { router } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';
import { Topics, throttle } from './topics';

export type LiveStatus = 'off' | 'connecting' | 'connected' | 'reconnecting' | 'disconnected' | 'failed';

interface Socket {
  join(topic: string, heard: () => void): void;
  leave(topic: string): void;
}

const key = import.meta.env.VITE_REVERB_APP_KEY as string | undefined;
let status: LiveStatus = key ? 'connecting' : 'off';
const watchers = new Set<() => void>();
let socket: Promise<Socket> | null = null;

function setStatus(next: LiveStatus) {
  const recovered = next === 'connected' && status !== 'connected' && status !== 'connecting';
  status = next;
  for (const watcher of watchers) watcher();
  // Signals sent while the socket was down are lost, so every listening page reads once.
  if (recovered) for (const topic of topics.active()) topics.fire(topic);
}

function xsrfToken(): string {
  const cookie = document.cookie.split('; ').find((part) => part.startsWith('XSRF-TOKEN='));
  return cookie ? decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) : '';
}

async function connect(): Promise<Socket> {
  const [{ default: Echo }, { default: Pusher }] = await Promise.all([import('laravel-echo'), import('pusher-js')]);
  const env = import.meta.env;
  const scheme = (env.VITE_REVERB_SCHEME as string | undefined) ?? 'https';
  const port = Number(env.VITE_REVERB_PORT ?? (scheme === 'https' ? 443 : 80));
  const echo = new Echo({
    broadcaster: 'reverb',
    Pusher,
    key: key!,
    wsHost: (env.VITE_REVERB_HOST as string | undefined) ?? window.location.hostname,
    wsPort: port,
    wssPort: port,
    forceTLS: scheme === 'https',
    enabledTransports: ['ws', 'wss'],
    namespace: false,
    auth: { headers: { 'X-XSRF-TOKEN': xsrfToken() } },
  });
  echo.connector.onConnectionChange((next) => setStatus(next));
  return {
    join: (topic, heard) => echo.private(topic).listen('.changed', heard),
    leave: (topic) => echo.leave(topic),
  };
}

const topics = new Topics(
  (topic) => {
    if (!key) return;
    socket ??= connect();
    void socket.then((open) => open.join(topic, () => topics.fire(topic)));
  },
  (topic) => void socket?.then((open) => open.leave(topic)),
);

/** The socket's state, for Settings. */
export function useLiveStatus(): LiveStatus {
  return useSyncExternalStore(
    (watch) => {
      watchers.add(watch);
      return () => watchers.delete(watch);
    },
    () => status,
    () => status,
  );
}

/**
 * Reloads the page's props when one of `topics` changes, at most once a second. `only` limits the
 * reload to those props, such as the sidebar badges.
 */
export function useLive(names: string[], only?: string[]): void {
  const joined = names.join(',');
  const fields = only?.join(',');
  useEffect(() => {
    if (!key) return;
    const reload = throttle(() => router.reload(fields ? { only: fields.split(',') } : {}), 1000);
    const stops = joined.split(',').map((topic) => topics.add(topic, reload));
    return () => stops.forEach((stop) => stop());
  }, [joined, fields]);
}
