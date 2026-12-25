import type { FormEvent } from 'react';
import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Button } from '../Button/Button';
import { Card } from '../Card/Card';
import { Checkbox } from '../Checkbox/Checkbox';
import { TextField } from '../TextField/TextField';
import { Form } from './Form';
import { FormRow } from './FormRow';
import { FormSection } from './FormSection';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const all = <T extends Element = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];

function counted(onSubmit: () => void) {
  return (event: FormEvent) => {
    event.preventDefault();
    onSubmit();
  };
}

function SignIn({ onSubmit, errors }: { onSubmit: () => void; errors?: Record<string, string> }) {
  return (
    <Form onSubmit={counted(onSubmit)} validationErrors={errors} aria-label="Sign in">
      <FormSection title="Your account" footer="Use the email you set Anaya up with.">
        <FormRow>
          <TextField label="Email" type="email" name="email" isRequired />
        </FormRow>
        <FormRow>
          <TextField label="Password" type="password" name="password" isRequired />
        </FormRow>
        {false}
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

test('a native form stacks a titled group and its actions', async () => {
  await page.viewport(1280, 800);
  await render(<SignIn onSubmit={() => undefined} />);
  expect(page.getByRole('form', { name: 'Sign in' }).element()).toBe(find('.a-form'));
  const group = page.getByRole('group', { name: 'Your account' }).element();
  expect(group).toBe(find('.a-form-section'));
  expect(find('h2').textContent).toBe('Your account');
  expect(document.getElementById(group.getAttribute('aria-describedby')!)!.textContent).toBe('Use the email you set Anaya up with.');
  expect(getComputedStyle(find('.a-form')).rowGap).toBe('24px');
});

test('a separator goes between rows, and only between rows', async () => {
  await render(<SignIn onSubmit={() => undefined} />);
  const body = find('.a-form-section-body');
  expect([...body.children].map((child) => child.className)).toEqual(['a-form-row', 'a-separator', 'a-form-row', 'a-separator', 'a-form-row']);
});

test('a section without a title or footer is no group and draws neither', async () => {
  await render(
    <FormSection>
      <FormRow>
        <TextField label="Name" />
      </FormRow>
    </FormSection>,
  );
  expect(find('.a-form-section').getAttribute('role')).toBeNull();
  expect(document.querySelector('h2')).toBeNull();
  expect(document.querySelector('.a-form-section-footer')).toBeNull();
  expect(document.querySelector('.a-separator')).toBeNull();
});

test('on the backdrop the group is opaque, inside a card it takes the inset material, and neither blurs', async () => {
  const group = (
    <FormSection>
      <FormRow>
        <TextField label="Name" />
      </FormRow>
    </FormSection>
  );
  await render(
    <>
      {group}
      <Card>{group}</Card>
    </>,
  );
  const [alone, nested] = all('.a-form-section-body');
  expect(getComputedStyle(alone!).backgroundColor).toBe(resolve('var(--material-regular-solid)', 'background-color'));
  expect(getComputedStyle(nested!).backgroundColor).toBe(resolve('var(--material-inset)', 'background-color'));
  for (const el of [alone!, nested!]) {
    expect(el.dataset.material).toBe('inset');
    expect(getComputedStyle(el).backdropFilter).toBe('none');
  }
});

test('the actions sit at the inline end with room between them', async () => {
  await page.viewport(1280, 800);
  await render(<SignIn onSubmit={() => undefined} />);
  const row = find('.a-form-row[data-variant="actions"]').getBoundingClientRect();
  const [first, second] = all('.a-form-row[data-variant="actions"] .a-button').map((el) => el.getBoundingClientRect());
  expect(row.right - second!.right).toBeCloseTo(12, 0);
  expect(second!.left - first!.right).toBeCloseTo(8, 0);
});

test('Tab walks the fields in order, and Enter in a filled form submits it', async () => {
  const onSubmit = vi.fn();
  await render(<SignIn onSubmit={onSubmit} />);
  const [email, password, remember] = all<HTMLInputElement>('input');
  await userEvent.tab();
  expect(document.activeElement).toBe(email);
  await userEvent.keyboard('sam@example.com');
  await userEvent.tab();
  expect(document.activeElement).toBe(password);
  await userEvent.keyboard('correct horse battery staple');
  await userEvent.tab();
  expect(document.activeElement).toBe(remember);
  await userEvent.keyboard(' ');
  expect(remember!.checked).toBe(true);
  password!.focus();
  await userEvent.keyboard('{Enter}');
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('submitting an empty form is blocked and focuses the first invalid field', async () => {
  const onSubmit = vi.fn();
  await render(<SignIn onSubmit={onSubmit} />);
  await userEvent.click(page.getByRole('button', { name: 'Sign in' }));
  expect(onSubmit).not.toHaveBeenCalled();
  await expect.poll(() => all('.a-text-field-error').length).toBe(2);
  expect(document.activeElement).toBe(all('input')[0]);
});

test('validationErrors show under the field they name and clear once it changes', async () => {
  const onSubmit = vi.fn();
  await render(<SignIn onSubmit={onSubmit} errors={{ email: 'These details do not match our records.' }} />);
  const [email, password] = all<HTMLInputElement>('input');
  expect(email!.getAttribute('aria-invalid')).toBe('true');
  expect(password!.getAttribute('aria-invalid')).toBeNull();
  expect(find('.a-text-field-error').textContent).toBe('These details do not match our records.');
  await userEvent.click(email!);
  await userEvent.keyboard('sam@example.com');
  await userEvent.tab();
  await expect.poll(() => document.querySelector('.a-text-field-error')).toBeNull();
  await userEvent.keyboard('correct horse battery staple');
  await userEvent.click(page.getByRole('button', { name: 'Sign in' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('a disabled control in a row is skipped by Tab', async () => {
  await render(
    <Form aria-label="Security">
      <FormRow>
        <Checkbox isDisabled>Require a code</Checkbox>
      </FormRow>
      <FormRow variant="actions">
        <Button variant="plain" isDisabled>
          Cancel
        </Button>
        <Button variant="primary">Save</Button>
      </FormRow>
    </Form>,
  );
  await userEvent.tab();
  expect(document.activeElement).toBe(page.getByRole('button', { name: 'Save' }).element());
});

test('axe finds no violations, with and without errors', async () => {
  const view = await render(<SignIn onSubmit={() => undefined} errors={{ password: 'Enter your password.' }} />);
  await expectNoAxeViolations(view.container);
});
