import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  Form,
  FormRow,
  FormSection,
  Logo,
  Page,
  Stack,
  Text,
  TextField,
} from '@anaya/ui';
import { passkeysSupported, signInWithPasskey } from '@/lib/webauthn';

interface Shared {
  status: string | null;
  [key: string]: unknown;
}

export default function Login() {
  const { status } = usePage<Shared>().props;
  const form = useForm({ email: '', password: '', remember: true });
  const [passkeyError, setPasskeyError] = useState<string | null>(null);
  const [passkeyBusy, setPasskeyBusy] = useState(false);

  // The server puts a wrong-credentials message on the email field, so any edit clears it.
  const edit = (field: 'email' | 'password', value: string) => {
    form.setData(field, value);
    form.clearErrors();
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/login', { onFinish: () => form.reset('password') });
  };

  const startPasskey = async () => {
    setPasskeyError(null);
    setPasskeyBusy(true);
    const result = await signInWithPasskey(form.data.email || undefined);
    setPasskeyBusy(false);
    if (result.ok) router.visit(result.data.redirect);
    else setPasskeyError(result.message);
  };

  return (
    <Page width="narrow">
      <Head title="Sign in" />
      <Stack gap="xl">
        <Stack gap="md" align="center">
          <Logo size="large" />
          <Text variant="large-title" as="h1">
            Sign in to Anaya
          </Text>
        </Stack>

        {status ? <Banner tone="success">{status}</Banner> : null}
        {passkeyError ? <Banner tone="critical">{passkeyError}</Banner> : null}

        <Form onSubmit={submit} validationErrors={form.errors} aria-label="Sign in">
          <FormSection>
            <FormRow>
              <TextField
                label="Email"
                type="email"
                name="email"
                autoComplete="username webauthn"
                isRequired
                autoFocus
                value={form.data.email}
                onChange={(value) => edit('email', value)}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="Password"
                type="password"
                name="password"
                autoComplete="current-password"
                isRequired
                value={form.data.password}
                onChange={(value) => edit('password', value)}
              />
            </FormRow>
            <FormRow>
              <Checkbox
                name="remember"
                isSelected={form.data.remember}
                onChange={(value) => form.setData('remember', value)}
              >
                Keep me signed in
              </Checkbox>
            </FormRow>
          </FormSection>
          <FormRow variant="actions">
            {passkeysSupported() ? (
              <Button variant="plain" onPress={startPasskey} isPending={passkeyBusy}>
                Use a passkey
              </Button>
            ) : null}
            <Button variant="primary" type="submit" isPending={form.processing}>
              Sign in
            </Button>
          </FormRow>
        </Form>
      </Stack>
    </Page>
  );
}
