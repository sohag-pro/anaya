import '@anaya/ui/source.css';
import { RouterProvider } from '@anaya/ui';
import { createInertiaApp, router } from '@inertiajs/react';
import { AppLayout } from './layouts/AppLayout';
import { registerServiceWorker } from './lib/push';

// Sign-in and error pages stand alone; every other page sits in the shell, which persists across visits.
const standalone = (name: string) => name === 'Error' || name === 'Privacy' || name.startsWith('Auth/');

void createInertiaApp({
  serverHead: true,
  title: (title) => (title ? `${title} · Anaya` : 'Anaya'),
  layout: (name) => (standalone(name) ? undefined : AppLayout),
  // The progress bar paints with an inline style, so it takes the accent token rather than a raw colour.
  progress: { color: 'var(--accent)' },
  withApp: (app) => <RouterProvider navigate={(href) => router.visit(href)}>{app}</RouterProvider>,
});

void registerServiceWorker();

if (import.meta.env.DEV && typeof document !== 'undefined') {
  document.addEventListener('laravel:restarted', (event) => {
    event.preventDefault();
    router.reload();
  });
}
