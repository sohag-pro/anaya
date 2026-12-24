// Browser side of the passkey ceremonies. The server sends WebAuthn options as JSON and takes the
// browser's answer as JSON, so the built-in JSON helpers on PublicKeyCredential do the encoding.

type Result<T> = { ok: true; data: T } | { ok: false; message: string };

function xsrfToken(): string | undefined {
  const cookie = document.cookie.split('; ').find((part) => part.startsWith('XSRF-TOKEN='));
  return cookie ? decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) : undefined;
}

async function postJson<T>(url: string, body: unknown): Promise<Result<T>> {
  const token = xsrfToken();
  const response = await fetch(url, {
    method: 'POST',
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

/** Whether this browser can run a passkey ceremony with the JSON helpers. */
export function passkeysSupported(): boolean {
  return (
    typeof window !== 'undefined' &&
    'PublicKeyCredential' in window &&
    typeof PublicKeyCredential.parseRequestOptionsFromJSON === 'function'
  );
}

function describe(error: unknown): string {
  if (error instanceof DOMException && error.name === 'NotAllowedError') {
    return 'The passkey request was cancelled or timed out.';
  }
  if (error instanceof DOMException && error.name === 'InvalidStateError') {
    return 'This device already has a passkey for Anaya.';
  }
  return 'Your browser could not use a passkey.';
}

const unsupported = { ok: false, message: "This browser doesn't support passkeys." } as const;

/** Signs in with a passkey and returns the page to open next. */
export async function signInWithPasskey(email?: string): Promise<Result<{ redirect: string }>> {
  if (!passkeysSupported()) return unsupported;
  const options = await postJson<{ publicKey: PublicKeyCredentialRequestOptionsJSON }>('/login/passkey/options', {
    email,
  });
  if (!options.ok) return options;

  let credential: Credential | null;
  try {
    credential = await navigator.credentials.get({
      publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(options.data.publicKey),
    });
  } catch (error) {
    return { ok: false, message: describe(error) };
  }
  if (!(credential instanceof PublicKeyCredential)) return { ok: false, message: describe(null) };

  return postJson<{ redirect: string }>('/login/passkey', { credential: credential.toJSON() });
}

/** Creates a passkey on this device and saves it under `name`. */
export async function addPasskey(name: string): Promise<Result<{ name: string }>> {
  if (!passkeysSupported()) return unsupported;
  const options = await postJson<{ publicKey: PublicKeyCredentialCreationOptionsJSON }>(
    '/settings/security/passkeys/options',
    {},
  );
  if (!options.ok) return options;

  let credential: Credential | null;
  try {
    credential = await navigator.credentials.create({
      publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(options.data.publicKey),
    });
  } catch (error) {
    return { ok: false, message: describe(error) };
  }
  if (!(credential instanceof PublicKeyCredential)) return { ok: false, message: describe(null) };

  return postJson<{ name: string }>('/settings/security/passkeys', { name, credential: credential.toJSON() });
}
