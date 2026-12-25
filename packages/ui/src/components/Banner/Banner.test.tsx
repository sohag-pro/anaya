import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Button } from '../Button/Button';
import { Banner, bannerTones } from './Banner';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test.each([
  ['info', 'status', 'info', 'Information'],
  ['success', 'status', 'check-circle', 'Success'],
  ['warning', 'alert', 'warning', 'Warning'],
  ['critical', 'alert', 'error', 'Error'],
] as const)('%s is a %s with its own glyph, spoken name, tint and ink', async (tone, role, icon, name) => {
  await render(<Banner tone={tone}>Message</Banner>);
  const el = find('.a-banner');
  expect(el.getAttribute('role')).toBe(role);
  const glyph = page.getByRole('img', { name }).element();
  expect(glyph.querySelector('use')!.getAttribute('href')!.split('#')[1]).toBe(icon);
  expect(getComputedStyle(glyph).color).toBe(resolve(`var(--tone-${tone}-ink)`));
  expect(getComputedStyle(find('.a-banner-content')).backgroundColor).toBe(resolve(`var(--tone-${tone}-tint)`, 'background-color'));
});

test('info is the default tone, on an opaque surface that does not blur', async () => {
  await render(<Banner>Message</Banner>);
  const el = find('.a-banner');
  expect(el.dataset.tone).toBe('info');
  expect(el.dataset.material).toBe('solid');
  expect(getComputedStyle(el).backdropFilter).toBe('none');
  expect(document.querySelector('.a-banner-title')).toBeNull();
  expect(document.querySelector('.a-banner-action')).toBeNull();
  expect(Banner.options.tone).toBe(bannerTones);
});

test('the announcement holds the tone, the title and the message', async () => {
  await render(
    <Banner tone="critical" title="Sign-in failed">
      These details do not match our records.
    </Banner>,
  );
  const alert = page.getByRole('alert').element();
  expect(find('.a-banner-title').textContent).toBe('Sign-in failed');
  expect(alert.textContent).toBe('Sign-in failedThese details do not match our records.');
  expect(alert.querySelector('[role="img"]')!.getAttribute('aria-label')).toBe('Error');
});

test('the action is reached by Tab and pressed by Enter, and sits at the inline end', async () => {
  await page.viewport(1280, 800);
  const onPress = vi.fn();
  await render(
    <Banner tone="warning" action={<Button variant="plain" onPress={onPress}>Turn on</Button>}>
      Two-factor sign-in is off.
    </Banner>,
  );
  await userEvent.tab();
  expect(document.activeElement).toBe(page.getByRole('button', { name: 'Turn on' }).element());
  await userEvent.keyboard('{Enter}');
  expect(onPress).toHaveBeenCalledTimes(1);
  const content = find('.a-banner-content').getBoundingClientRect();
  expect(content.right - find('.a-banner-action').getBoundingClientRect().right).toBeCloseTo(16, 0);
});

test('in a narrow column the action wraps under the message and nothing overflows', async () => {
  await render(
    <div style={{ inlineSize: 240 }}>
      <Banner action={<Button variant="plain">Resend the link</Button>}>We sent a sign-in link to sam@example.com.</Banner>
    </div>,
  );
  const body = find('.a-banner-body').getBoundingClientRect();
  expect(find('.a-banner-action').getBoundingClientRect().top).toBeGreaterThanOrEqual(body.bottom);
  expect(find('.a-banner').scrollWidth).toBeLessThanOrEqual(240);
});

test('axe finds no violations in any tone', async () => {
  const view = await render(
    <>
      {bannerTones.map((tone) => (
        <Banner key={tone} tone={tone} title="Title" action={<Button variant="plain">Open {tone}</Button>}>
          Message
        </Banner>
      ))}
    </>,
  );
  await expectNoAxeViolations(view.container);
});
