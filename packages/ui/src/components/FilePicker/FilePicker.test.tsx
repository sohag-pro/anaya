import { expect, test, vi } from 'vitest';
import { userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Card } from '../Card/Card';
import { accepts, FilePicker } from './FilePicker';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const zone = () => find('.a-file-picker-zone');
const input = () => find<HTMLInputElement>('input[type="file"]');

const photo = () => new File(['photo'], 'lake.png', { type: 'image/png' });
const manual = () => new File(['%PDF'], 'manual.pdf', { type: 'application/pdf' });
const song = () => new File(['song'], 'song.mp3', { type: 'audio/mpeg' });

function drag(type: 'dragenter' | 'dragover' | 'drop' | 'dragleave', files: File[]) {
  const data = new DataTransfer();
  for (const file of files) data.items.add(file);
  // A script can set effectAllowed only during dragstart, so the test stands in for a drag from the desktop.
  Object.defineProperty(data, 'effectAllowed', { value: 'all' });
  // A file made in a script has no file system entry, which React Aria reads to tell files from folders.
  const entry = vi.spyOn(DataTransferItem.prototype, 'webkitGetAsEntry').mockReturnValue({ isFile: true } as FileSystemEntry);
  const event = new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data, clientX: 10, clientY: 10 });
  zone().dispatchEvent(event);
  entry.mockRestore();
}

const picker = (props: Partial<Parameters<typeof FilePicker>[0]> = {}) => (
  <Card>
    <FilePicker label="Attachments" description="Images and PDFs." onSelect={() => {}} {...props} />
  </Card>
);

test('a drop target with its label, description, a Choose files button and the drop hint', async () => {
  const view = await render(picker());
  expect(find('.a-file-picker-label').textContent).toBe('Attachments');
  expect(find('.a-file-picker-description').textContent).toBe('Images and PDFs.');
  expect(find('.a-file-picker-hint').textContent).toBe('or drop them here');
  await expect.element(view.getByRole('button', { name: 'Choose files' })).toBeInTheDocument();
  expect(find('.a-file-picker-zone > .a-icon use').getAttribute('href')).toMatch(/#upload$/);
  expect(getComputedStyle(zone()).borderTopStyle).toBe('dashed');
});

test('the file input takes the accepted types and the multiple flag', async () => {
  await render(picker({ allowsMultiple: true, acceptedFileTypes: ['image/*', '.pdf'] }));
  expect(input().accept).toBe('image/*,.pdf');
  expect(input().multiple).toBe(true);
});

test('choosing files calls onSelect with an array of File', async () => {
  const onSelect = vi.fn();
  await render(picker({ allowsMultiple: true, onSelect }));
  await userEvent.upload(input(), [photo(), manual()]);
  expect(onSelect).toHaveBeenCalledTimes(1);
  const files = onSelect.mock.calls[0]![0] as File[];
  expect(Array.isArray(files)).toBe(true);
  expect(files.map((file) => file.name)).toEqual(['lake.png', 'manual.pdf']);
});

test('dragging files over shows the drop state, and dropping delivers the accepted ones', async () => {
  const onSelect = vi.fn();
  await render(picker({ allowsMultiple: true, acceptedFileTypes: ['image/*', '.pdf'], onSelect }));
  drag('dragenter', [photo()]);
  drag('dragover', [photo()]);
  await vi.waitFor(() => expect(zone().hasAttribute('data-drop-target')).toBe(true));
  const style = getComputedStyle(zone());
  expect(style.borderTopStyle).toBe('solid');
  expect(style.borderTopColor).toBe(resolve('var(--accent)', 'border-top-color'));
  drag('drop', [photo(), song(), manual()]);
  await vi.waitFor(() => expect(onSelect).toHaveBeenCalledTimes(1));
  expect((onSelect.mock.calls[0]![0] as File[]).map((file) => file.name)).toEqual(['lake.png', 'manual.pdf']);
  await vi.waitFor(() => expect(zone().hasAttribute('data-drop-target')).toBe(false));
});

test('without allowsMultiple a drop delivers one file, and a drop of nothing accepted calls nothing', async () => {
  const onSelect = vi.fn();
  await render(picker({ acceptedFileTypes: ['image/*'], onSelect }));
  drag('dragenter', [song()]);
  drag('dragover', [song()]);
  drag('drop', [song()]);
  drag('dragenter', [photo()]);
  drag('dragover', [photo()]);
  drag('drop', [photo(), photo()]);
  await vi.waitFor(() => expect(onSelect).toHaveBeenCalledTimes(1));
  expect((onSelect.mock.calls[0]![0] as File[]).length).toBe(1);
});

test('accepts matches MIME types, wildcards and extensions', () => {
  expect(accepts(photo(), undefined)).toBe(true);
  expect(accepts(photo(), [])).toBe(true);
  expect(accepts(photo(), ['image/png'])).toBe(true);
  expect(accepts(photo(), ['image/*'])).toBe(true);
  expect(accepts(manual(), ['.PDF'])).toBe(true);
  expect(accepts(song(), ['image/*', '.pdf'])).toBe(false);
});

test('Tab reaches the drop target, named by its label, then the Choose files button, each with a focus ring', async () => {
  const view = await render(picker());
  await userEvent.tab();
  await expect.element(view.getByRole('button', { name: 'Drop files Attachments' })).toHaveFocus();
  await vi.waitFor(() => expect(zone().hasAttribute('data-focus-visible')).toBe(true));
  expect(getComputedStyle(zone()).outlineStyle).not.toBe('none');
  await userEvent.tab();
  const button = view.getByRole('button', { name: 'Choose files' });
  await expect.element(button).toHaveFocus();
  await vi.waitFor(() => expect(button.element().hasAttribute('data-focus-visible')).toBe(true));
});

test('an error marks the drop target invalid, describes it and shows the message', async () => {
  await render(picker({ errorMessage: 'That file is too large.' }));
  expect(zone().hasAttribute('data-invalid')).toBe(true);
  expect(find('.a-file-picker-error').textContent).toBe('That file is too large.');
  const dropButton = find('.a-file-picker-zone button');
  await vi.waitFor(() => expect(dropButton.getAttribute('aria-describedby')).toBeTruthy());
  const ids = (dropButton.getAttribute('aria-describedby') ?? '').split(' ');
  const texts = ids.map((id) => document.getElementById(id)?.textContent);
  expect(texts).toContain('That file is too large.');
  expect(texts).toContain('Images and PDFs.');
  expect(getComputedStyle(zone()).borderTopColor).toBe(resolve('var(--text-field-border-invalid)', 'border-top-color'));
});

test('disabled, the button cannot be pressed and the picker dims', async () => {
  const onSelect = vi.fn();
  const view = await render(picker({ isDisabled: true, onSelect }));
  await expect.element(view.getByRole('button', { name: 'Choose files' })).toBeDisabled();
  expect(find('.a-file-picker').hasAttribute('data-disabled')).toBe(true);
  expect(Number(getComputedStyle(find('.a-file-picker')).opacity)).toBeLessThan(1);
});

test('axe finds no violations, with and without an error', async () => {
  const view = await render(picker());
  await expectNoAxeViolations(view.container);
  await view.rerender(picker({ errorMessage: 'That file is too large.' }));
  await expectNoAxeViolations(view.container);
});
