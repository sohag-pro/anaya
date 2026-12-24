import type { FormEvent } from 'react';
import { defineGallery } from '../../gallery';
import { Button } from '../Button/Button';
import { Checkbox } from '../Checkbox/Checkbox';
import { TextField } from '../TextField/TextField';
import { Form } from './Form';
import { FormRow } from './FormRow';
import { FormSection } from './FormSection';

const stay = (event: FormEvent) => event.preventDefault();

function SignIn() {
  return (
    <Form onSubmit={stay} aria-label="Sign in">
      <FormSection title="Your account" footer="Use the email you set Anaya up with.">
        <FormRow>
          <TextField label="Email" type="email" name="email" autoComplete="username" isRequired />
        </FormRow>
        <FormRow>
          <TextField label="Password" type="password" name="password" autoComplete="current-password" isRequired />
        </FormRow>
        <FormRow>
          <Checkbox name="remember">Stay signed in</Checkbox>
        </FormRow>
      </FormSection>
      <FormRow variant="actions">
        <Button variant="plain">Forgot password</Button>
        <Button variant="primary" type="submit">
          Sign in
        </Button>
      </FormRow>
    </Form>
  );
}

export default [
  defineGallery({
    name: 'Form',
    options: Form.options,
    render: () => <SignIn />,
    extras: [
      {
        label: 'On the backdrop, with a server error',
        render: () => (
          <Form onSubmit={stay} aria-label="Change password" validationErrors={{ current: 'That is not your current password.' }}>
            <FormSection title="Change password">
              <FormRow>
                <TextField label="Current password" type="password" name="current" autoComplete="current-password" />
              </FormRow>
              <FormRow>
                <TextField label="New password" type="password" name="next" autoComplete="new-password" />
              </FormRow>
              <FormRow variant="actions">
                <Button variant="primary" type="submit">
                  Change password
                </Button>
              </FormRow>
            </FormSection>
          </Form>
        ),
      },
    ],
  }),
  defineGallery({
    name: 'FormRow',
    options: FormRow.options,
    render: ({ variant }) =>
      variant === 'field' ? (
        <FormRow variant={variant}>
          <TextField label="Name" placeholder="Sam Rivera" autoComplete="name" />
        </FormRow>
      ) : (
        <FormRow variant={variant}>
          <Button variant="plain">Cancel</Button>
          <Button variant="primary">Save</Button>
        </FormRow>
      ),
  }),
];
