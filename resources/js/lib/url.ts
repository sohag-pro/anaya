// Deep links that open something on arrival, such as the command palette's "New task".

/** Whether the URL asks the page to open its create form, and drops the ask so a reload does not repeat it. */
export function takeCreate(): boolean {
  if (typeof window === 'undefined') return false;
  const url = new URL(window.location.href);
  if (url.searchParams.get('create') !== '1') return false;
  url.searchParams.delete('create');
  window.history.replaceState(window.history.state, '', url.pathname + url.search + url.hash);
  return true;
}
