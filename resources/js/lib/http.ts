// JSON requests outside Inertia, for browser APIs such as passkeys and push that hand the server a
// JSON body. The XSRF cookie goes back as a header, the way Inertia's own requests send it.

export type JsonResult<T> = { ok: true; data: T } | { ok: false; message: string };

function xsrfToken(): string | undefined {
  const cookie = document.cookie.split('; ').find((part) => part.startsWith('XSRF-TOKEN='));
  return cookie ? decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) : undefined;
}

export async function sendJson<T>(method: 'POST' | 'DELETE', url: string, body: unknown): Promise<JsonResult<T>> {
  const token = xsrfToken();
  const response = await fetch(url, {
    method,
    credentials: 'same-origin',
    headers: {
      Accept: 'application/json',
      'Content-Type': 'application/json',
      ...(token ? { 'X-XSRF-TOKEN': token } : {}),
    },
    body: JSON.stringify(body),
  });
  const data: unknown = await response.json().catch(() => null);
  if (response.ok) return { ok: true, data: data as T };
  const message =
    data && typeof data === 'object' && 'message' in data && typeof data.message === 'string'
      ? data.message
      : 'Something went wrong. Try again.';
  return { ok: false, message };
}

export function postJson<T>(url: string, body: unknown): Promise<JsonResult<T>> {
  return sendJson<T>('POST', url, body);
}
