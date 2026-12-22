import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { needsYouItems, planTasks } from '../content/overview';
import { useState } from 'react';
import { Button } from '@anaya/ui';
import { expectCompositionOnly } from './source-scan';
import { PlanSheet } from './PlanSheet';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './PlanSheet.tsx?raw';

const callbacks = () => ({ onApprove: vi.fn(), onChange: vi.fn(), onCancel: vi.fn() });
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]');

test('renders the plan with five tasks and passes axe', async () => {
  await render(<PlanSheet item={needsYouItems[0]!} tasks={planTasks} {...callbacks()} />);
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  expect(dialog()!.querySelector('h2')!.textContent).toBe('Plan for Add CSV export to invoices');
  expect(dialog()!.querySelectorAll('.a-list-item')).toHaveLength(5);
  expect(dialog()!.textContent).toContain('Estimated 38 agent calls, about 2 hours.');
  await expectNoAxeViolations(dialog()!);
});

test('each button calls its own callback', async () => {
  const spies = callbacks();
  await render(<PlanSheet item={needsYouItems[0]!} tasks={planTasks} {...spies} />);
  for (const [name, spy] of [['Approve and start', spies.onApprove], ['Ask for changes', spies.onChange], ['Cancel', spies.onCancel]] as const) {
    await userEvent.click(page.getByRole('button', { name }));
    expect(spy).toHaveBeenCalledTimes(1);
  }
  expect([spies.onApprove, spies.onChange, spies.onCancel].map((spy) => spy.mock.calls.length)).toEqual([1, 1, 1]);
});

function Harness({ unmount }: { unmount: boolean }) {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Button onPress={() => setOpen(true)}>Open</Button>
      {(isOpen || !unmount) && (
        <PlanSheet isOpen={isOpen} item={needsYouItems[0]!} tasks={planTasks} {...callbacks()} onCancel={() => setOpen(false)} />
      )}
    </>
  );
}

test.each([
  ['closed through isOpen', false],
  ['unmounted', true],
])('traps focus, and Escape returns it to the opener when the sheet is %s', async (_how, unmount) => {
  await render(<Harness unmount={unmount} />);
  const opener = page.getByRole('button', { name: 'Open' });
  await userEvent.click(opener);
  await vi.waitFor(() => expect(dialog()?.contains(document.activeElement)).toBe(true));
  for (let i = 0; i < 6; i++) {
    await userEvent.tab();
    expect(dialog()!.contains(document.activeElement), `Tab ${i + 1} stays inside`).toBe(true);
  }
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(dialog()).toBeNull());
  await vi.waitFor(() => expect(document.activeElement).toBe(opener.element()));
});

test('PlanSheet only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
