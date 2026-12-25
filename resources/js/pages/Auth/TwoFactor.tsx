import { useState, type FormEvent } from 'react';
import { Head, router, useForm } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  Form,
  FormRow,
  FormSection,
  Link,
  Logo,
  Page,
  Stack,
  Text,
  TextField,
} from '@anaya/ui';
import { passkeysSupported, signInWithPasskey } from '@/lib/webauthn';

interface Props {
  email: string;
  hasTotp: boolean;
  hasPasskey: boolean;
}

export default function TwoFactor({ email, hasTotp, hasPasskey }: Props) {
  const form = useForm({ code: '', trust: true });
  const [passkeyError, setPasskeyError] = useState<string | null>(null);
  const [passkeyBusy, setPasskeyBusy] = useState(false);
  const offerPasskey = hasPasskey && passkeysSupported();

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/login/two-factor', { onError: () => form.reset('code') });
  };

  const startPasskey = async () => {
    setPasskeyError(null);
    setPasskeyBusy(true);
    const result = await signInWithPasskey();
    setPasskeyBusy(false);
    if (result.ok) router.visit(result.data.redirect);
    else setPasskeyError(result.message);
  };

  return (
    <Page width="narrow">
      <Head title="Verification code" />
      <Stack gap="xl">
        <Stack gap="md" align="center">
          <Logo size="large" />
          <Text variant="large-title" as="h1">
            {hasTotp ? 'Enter your code' : 'Use your passkey'}
          </Text>
          <Text color="secondary" as="p">
            Signing in as {email}
          </Text>
        </Stack>

        {passkeyError ? <Banner tone="critical">{passkeyError}</Banner> : null}

        {hasTotp ? (
          <Form onSubmit={submit} validationErrors={form.errors} aria-label="Verification code">
            <FormSection footer="Open your authenticator app to see the 6-digit code for Anaya.">
              <FormRow>
                <TextField
                  label="Verification code"
                  name="code"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  isRequired
                  autoFocus
                  value={form.data.code}
                  onChange={(value) => {
                    form.setData('code', value);
                    form.clearErrors('code');
                  }}
                />
              </FormRow>
              <FormRow>
                <Checkbox name="trust" isSelected={form.data.trust} onChange={(value) => form.setData('trust', value)}>
                  Trust this browser for 30 days
                </Checkbox>
              </FormRow>
            </FormSection>
            <FormRow variant="actions">
              {offerPasskey ? (
                <Button variant="plain" onPress={startPasskey} isPending={passkeyBusy}>
                  Use a passkey
                </Button>
              ) : null}
              <Button variant="primary" type="submit" isPending={form.processing}>
                Verify
              </Button>
            </FormRow>
          </Form>
        ) : (
          <Stack gap="md" align="center">
            {offerPasskey ? (
              <Button variant="primary" onPress={startPasskey} isPending={passkeyBusy}>
                Use a passkey
              </Button>
            ) : (
              <Banner tone="warning">This browser can't use passkeys. Sign in from a browser that can.</Banner>
            )}
          </Stack>
        )}

        <Stack align="center">
          <Link href="/login">Sign in as someone else</Link>
        </Stack>
      </Stack>
    </Page>
  );
}
