import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  FormSection,
  List,
  ListRow,
  Page,
  PageHeader,
  QrCode,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Text,
  TextField,
} from '@anaya/ui';
import { formatDate, formatMinutes, formatRelative } from '@/lib/format';
import { describeUserAgent } from '@/lib/userAgent';
import { addPasskey, passkeysSupported } from '@/lib/webauthn';

interface Browser {
  userAgent: string | null;
  ipAddress: string | null;
  current: boolean;
}

interface TrustedBrowser extends Browser {
  id: number;
  lastUsedAt: string;
  expiresAt: string;
}

interface SignedInBrowser extends Browser {
  lastActiveAt: string;
}

interface Passkey {
  id: number;
  name: string;
  createdAt: string;
  lastUsedAt: string | null;
}

interface Props {
  email: string;
  mustEnroll: boolean;
  sudoSecondsLeft: number | null;
  totp: {
    enabled: boolean;
    confirmedAt: string | null;
    enrolling: { secret: string; qrSvg: string | null } | null;
  };
  passkeys: Passkey[];
  sessions: SignedInBrowser[];
  trustedBrowsers: TrustedBrowser[];
  status: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

/** The 32-character secret in groups of four, which is easier to type into an app by hand. */
const grouped = (secret: string) => secret.match(/.{1,4}/g)?.join(' ') ?? secret;

export default function Security() {
  const { email, mustEnroll, sudoSecondsLeft, totp, passkeys, sessions, trustedBrowsers, status } =
    usePage<Props>().props;
  const sudoOpen = sudoSecondsLeft !== null;

  return (
    <Page width="readable">
      <Head title="Security" />
      <PageHeader title="Security" subtitle={email} />
      <Stack gap="section">
        {mustEnroll ? (
          <Banner tone="warning" title="Add a second sign-in method">
            Anaya needs an authenticator app or a passkey on your account before the rest of the app opens.
          </Banner>
        ) : null}
        {status ? <Banner tone="success">{status}</Banner> : null}

        <ConfirmPassword sudoSecondsLeft={sudoSecondsLeft} />
        <AuthenticatorApp totp={totp} sudoOpen={sudoOpen} />
        <Passkeys passkeys={passkeys} sudoOpen={sudoOpen} />
        <TrustedBrowsers browsers={trustedBrowsers} />
        <SignedInBrowsers browsers={sessions} />
      </Stack>
    </Page>
  );
}

function ConfirmPassword({ sudoSecondsLeft }: { sudoSecondsLeft: number | null }) {
  const form = useForm({ password: '' });

  if (sudoSecondsLeft !== null) {
    return (
      <Banner tone="info">
        Password confirmed. You can change sign-in methods for {formatMinutes(sudoSecondsLeft)}.
      </Banner>
    );
  }

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/settings/security/confirm-password', { ...keep, onFinish: () => form.reset('password') });
  };

  return (
    <Section title="Confirm your password">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="Confirm your password">
        <FormSection footer="Adding or removing a sign-in method needs your password. It stays confirmed for 10 minutes.">
          <FormRow>
            <TextField
              label="Password"
              type="password"
              name="password"
              autoComplete="current-password"
              isRequired
              value={form.data.password}
              onChange={(value) => {
                  form.setData('password', value);
                  form.clearErrors('password');
                }}
            />
          </FormRow>
          <FormRow variant="actions">
            <Button variant="primary" type="submit" isPending={form.processing}>
              Confirm password
            </Button>
          </FormRow>
        </FormSection>
      </Form>
    </Section>
  );
}

function AuthenticatorApp({ totp, sudoOpen }: { totp: Props['totp']; sudoOpen: boolean }) {
  const code = useForm({ code: '' });
  const [removing, setRemoving] = useState(false);
  const [startError, setStartError] = useState<string | null>(null);

  const start = () =>
    router.post('/settings/security/totp', {}, { ...keep, onError: (errors) => setStartError(errors.password ?? null) });

  const confirm = (event: FormEvent) => {
    event.preventDefault();
    code.post('/settings/security/totp/confirm', { ...keep, onError: () => code.reset('code') });
  };

  if (totp.enrolling) {
    return (
      <Section title="Authenticator app">
        <Stack gap="lg">
          <Stack gap="md" align="center">
            {totp.enrolling.qrSvg ? (
              <QrCode svg={totp.enrolling.qrSvg} label="QR code for your authenticator app" />
            ) : null}
            <Text color="secondary" as="p">
              Scan the code with your authenticator app, or enter this key:
            </Text>
            <Text variant="headline" numeric as="p">
              {grouped(totp.enrolling.secret)}
            </Text>
          </Stack>
          <Form onSubmit={confirm} validationErrors={code.errors} aria-label="Confirm the authenticator app">
            <FormSection footer="Enter the 6-digit code the app shows for Anaya.">
              <FormRow>
                <TextField
                  label="Verification code"
                  name="code"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  isRequired
                  value={code.data.code}
                  onChange={(value) => {
                    code.setData('code', value);
                    code.clearErrors('code');
                  }}
                />
              </FormRow>
              <FormRow variant="actions">
                <Button variant="plain" onPress={() => router.delete('/settings/security/totp/pending', keep)}>
                  Cancel
                </Button>
                <Button variant="primary" type="submit" isPending={code.processing}>
                  Turn on
                </Button>
              </FormRow>
            </FormSection>
          </Form>
        </Stack>
      </Section>
    );
  }

  return (
    <Section title="Authenticator app">
      <Stack gap="md">
        {startError ? <Banner tone="critical">{startError}</Banner> : null}
        <List>
          {totp.enabled && totp.confirmedAt ? (
            <ListRow
              title={<StatusLabel tone="success" label="On" />}
              subtitle={`Added ${formatDate(totp.confirmedAt)}`}
              trailing={
                <Button variant="plain" tone="critical" onPress={() => setRemoving(true)}>
                  Remove
                </Button>
              }
            />
          ) : (
            <ListRow
              title={<StatusLabel tone="neutral" label="Off" />}
              subtitle="Asks for a 6-digit code after your password on browsers you haven't trusted."
              trailing={
                <Button variant="plain" onPress={start} isDisabled={!sudoOpen}>
                  Set up
                </Button>
              }
            />
          )}
        </List>
      </Stack>
      <RemoveAuthenticator isOpen={removing} onOpenChange={setRemoving} />
    </Section>
  );
}

function RemoveAuthenticator({ isOpen, onOpenChange }: { isOpen: boolean; onOpenChange(open: boolean): void }) {
  const form = useForm({ password: '' });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.delete('/settings/security/totp', {
      ...keep,
      onSuccess: () => onOpenChange(false),
      onFinish: () => form.reset('password'),
    });
  };

  return (
    <Sheet isOpen={isOpen} onOpenChange={onOpenChange} title="Remove the authenticator app?">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="Remove the authenticator app">
        <Stack gap="lg">
          <Text as="p">
            Anaya will stop asking for its codes. Your password and passkeys keep working, and you can set up an
            app again later.
          </Text>
          <FormSection>
            <FormRow>
              <TextField
                label="Password"
                type="password"
                name="password"
                autoComplete="current-password"
                isRequired
                value={form.data.password}
                onChange={(value) => {
                  form.setData('password', value);
                  form.clearErrors('password');
                }}
              />
            </FormRow>
          </FormSection>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => onOpenChange(false)}>
              Keep it
            </Button>
            <Button variant="primary" tone="critical" type="submit" isPending={form.processing}>
              Remove
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}

function Passkeys({ passkeys, sudoOpen }: { passkeys: Passkey[]; sudoOpen: boolean }) {
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const supported = passkeysSupported();

  const add = async (event: FormEvent) => {
    event.preventDefault();
    setError(null);
    setBusy(true);
    const result = await addPasskey(name);
    setBusy(false);
    if (!result.ok) return setError(result.message);
    setName('');
    router.reload();
  };

  return (
    <Section title="Passkeys">
      <Stack gap="md">
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {passkeys.length > 0 ? (
          <List>
            {passkeys.map((passkey) => (
              <ListRow
                key={passkey.id}
                title={passkey.name}
                subtitle={
                  passkey.lastUsedAt
                    ? `Added ${formatDate(passkey.createdAt)} · Used ${formatRelative(passkey.lastUsedAt)}`
                    : `Added ${formatDate(passkey.createdAt)} · Not used yet`
                }
                trailing={
                  <Button
                    variant="plain"
                    tone="critical"
                    isDisabled={!sudoOpen}
                    onPress={() => router.delete(`/settings/security/passkeys/${passkey.id}`, keep)}
                  >
                    Remove
                  </Button>
                }
              />
            ))}
          </List>
        ) : null}
        {supported ? (
          <Form onSubmit={add} aria-label="Add a passkey">
            <FormSection footer="A passkey signs you in with your fingerprint, face or device PIN, in place of your password and code.">
              <FormRow>
                <TextField
                  label="Name"
                  name="name"
                  placeholder="Laptop"
                  description="Helps you tell your passkeys apart."
                  maxLength={80}
                  value={name}
                  onChange={setName}
                />
              </FormRow>
              <FormRow variant="actions">
                <Button variant="primary" type="submit" isPending={busy} isDisabled={!sudoOpen}>
                  Add a passkey
                </Button>
              </FormRow>
            </FormSection>
          </Form>
        ) : (
          <Text color="secondary" as="p">
            This browser can't create passkeys.
          </Text>
        )}
      </Stack>
    </Section>
  );
}

function browserTitle(browser: Browser) {
  const name = describeUserAgent(browser.userAgent);
  return browser.current ? `${name} · This browser` : name;
}

function TrustedBrowsers({ browsers }: { browsers: TrustedBrowser[] }) {
  return (
    <Section title="Trusted browsers">
      {browsers.length === 0 ? (
        <Text color="secondary" as="p">
          No browser skips the code. Tick "Trust this browser" when you sign in to add one.
        </Text>
      ) : (
        <List>
          {browsers.map((browser) => (
            <ListRow
              key={browser.id}
              title={browserTitle(browser)}
              subtitle={`Used ${formatRelative(browser.lastUsedAt)} · Trusted until ${formatDate(browser.expiresAt)}`}
              trailing={
                <Button
                  variant="plain"
                  onPress={() => router.delete(`/settings/security/trusted-browsers/${browser.id}`, keep)}
                >
                  Forget
                </Button>
              }
            />
          ))}
        </List>
      )}
    </Section>
  );
}

function SignedInBrowsers({ browsers }: { browsers: SignedInBrowser[] }) {
  const [confirming, setConfirming] = useState(false);
  const form = useForm({ password: '' });
  const others = browsers.filter((browser) => !browser.current).length;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/settings/security/sign-out-others', {
      ...keep,
      onSuccess: () => setConfirming(false),
      onFinish: () => form.reset('password'),
    });
  };

  return (
    <Section title="Signed-in browsers">
      <Stack gap="md">
        <List>
          {browsers.map((browser, index) => (
            <ListRow
              key={index}
              title={browserTitle(browser)}
              subtitle={
                browser.ipAddress
                  ? `Active ${formatRelative(browser.lastActiveAt)} · ${browser.ipAddress}`
                  : `Active ${formatRelative(browser.lastActiveAt)}`
              }
            />
          ))}
        </List>
        {others > 0 ? (
          <Stack align="start">
            <Button variant="plain" tone="critical" onPress={() => setConfirming(true)}>
              Sign out other browsers
            </Button>
          </Stack>
        ) : null}
      </Stack>
      <Sheet isOpen={confirming} onOpenChange={setConfirming} title="Sign out other browsers?">
        <Form onSubmit={submit} validationErrors={form.errors} aria-label="Sign out other browsers">
          <Stack gap="lg">
            <Text as="p">
              Every other browser signs out and has to enter a code again next time. This browser stays signed in.
            </Text>
            <FormSection>
              <FormRow>
                <TextField
                  label="Password"
                  type="password"
                  name="password"
                  autoComplete="current-password"
                  isRequired
                  value={form.data.password}
                  onChange={(value) => {
                  form.setData('password', value);
                  form.clearErrors('password');
                }}
                />
              </FormRow>
            </FormSection>
            <FormRow variant="actions">
              <Button variant="plain" onPress={() => setConfirming(false)}>
                Cancel
              </Button>
              <Button variant="primary" tone="critical" type="submit" isPending={form.processing}>
                Sign out others
              </Button>
            </FormRow>
          </Stack>
        </Form>
      </Sheet>
    </Section>
  );
}
