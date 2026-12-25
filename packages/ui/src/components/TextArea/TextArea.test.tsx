import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Form } from '../Form/Form';
import { TextArea } from './TextArea';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const field = () => find<HTMLTextAreaElement>('.a-text-area-input');

const describedBy = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent);

test('a labelled, bordered multi-line field of four rows, with its description above it', async () => {
  await page.viewport(1280, 800);
  await render(<TextArea label="Notes" description="Only you see these." placeholder="Anything to remember" />);
  const label = find('.a-text-area-label');
  expect(label.tagName).toBe('LABEL');
  expect(field().tagName).toBe('TEXTAREA');
  expect(field().labels?.[0]).toBe(label);
  expect(field().rows).toBe(4);
  expect(field().placeholder).toBe('Anything to remember');
  expect(describedBy(field())).toEqual(['Only you see these.']);
  const style = getComputedStyle(field());
  expect(style.borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
  expect(style.borderTopLeftRadius).toBe(getComputedStyle(document.documentElement).getPropertyValue('--radius-row').trim());
  expect(style.resize).toBe('block');
  const description = find('.a-text-area-description').getBoundingClientRect();
  expect(label.getBoundingClientRect().bottom).toBeLessThanOrEqual(description.top);
  expect(description.bottom).toBeLessThanOrEqual(field().getBoundingClientRect().top);
});

test('rows sets the height, and Enter adds a line instead of submitting', async () => {
  const onSubmit = vi.fn();
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <TextArea label="Short" rows={2} />
      <TextArea label="Long" rows={6} />
    </form>,
  );
  const [short, long] = document.querySelectorAll<HTMLTextAreaElement>('.a-text-area-input');
  expect(long!.getBoundingClientRect().height).toBeGreaterThan(short!.getBoundingClientRect().height * 2);
  await userEvent.click(short!);
  await userEvent.keyboard('First{Enter}Second');
  expect(short!.value).toBe('First\nSecond');
  expect(onSubmit).not.toHaveBeenCalled();
});

test('Tab reaches the field and shows the focus ring, and typing reports the value', async () => {
  const onChange = vi.fn();
  await render(<TextArea label="Notes" onChange={onChange} />);
  await userEvent.tab();
  expect(document.activeElement).toBe(field());
  await expect.poll(() => field().hasAttribute('data-focused')).toBe(true);
  expect(getComputedStyle(field()).outlineWidth).toBe('3px');
  await userEvent.keyboard('Call Sam');
  expect(onChange).toHaveBeenLastCalledWith('Call Sam');
});

test('errorMessage marks it invalid, describes it and does not stop the submit', async () => {
  const onSubmit = vi.fn();
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <TextArea label="Reason" name="reason" isRequired defaultValue="Done" errorMessage="Say a little more." />
      <button type="submit">Close review</button>
    </form>,
  );
  expect(field().getAttribute('aria-invalid')).toBe('true');
  expect(describedBy(field())).toEqual(['Say a little more.']);
  expect(getComputedStyle(field()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  await userEvent.click(page.getByRole('button', { name: 'Close review' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('Form validationErrors reach it by name and clear once it changes', async () => {
  await render(
    <Form aria-label="Review" validationErrors={{ reason: 'Say why you are closing this review.' }}>
      <TextArea label="Reason" name="reason" />
    </Form>,
  );
  expect(find('.a-text-area-error').textContent).toBe('Say why you are closing this review.');
  await userEvent.click(field());
  await userEvent.keyboard('Fixed upstream');
  field().blur();
  await expect.poll(() => document.querySelector('.a-text-area-error')).toBeNull();
});

test('a disabled field is dimmed, cannot be resized and is skipped by Tab', async () => {
  await render(
    <>
      <TextArea label="Notes" isDisabled />
      <TextArea label="Message" />
    </>,
  );
  const [disabled, next] = document.querySelectorAll<HTMLTextAreaElement>('.a-text-area-input');
  expect(disabled!.disabled).toBe(true);
  expect(getComputedStyle(find('.a-text-area')).opacity).toBe('0.4');
  expect(getComputedStyle(disabled!).resize).toBe('none');
  await userEvent.tab();
  expect(document.activeElement).toBe(next);
});

test('in compact the text is 17px, so focusing it never zooms the page', async () => {
  await page.viewport(390, 844);
  await render(<TextArea label="Notes" />);
  expect(getComputedStyle(field()).fontSize).toBe('17px');
});

test('axe finds no violations, valid or not', async () => {
  const view = await render(
    <>
      <TextArea label="Notes" description="Only you see these." />
      <TextArea label="Reason" errorMessage="Say why you are closing this review." />
      <TextArea label="Message" isDisabled />
    </>,
  );
  await expectNoAxeViolations(view.container);
});
