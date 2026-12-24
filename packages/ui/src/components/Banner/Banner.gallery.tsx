import { defineGallery } from '../../gallery';
import { Button } from '../Button/Button';
import { Banner, type BannerTone } from './Banner';

const samples: Record<BannerTone, { title: string; message: string }> = {
  info: { title: 'Check your email', message: 'We sent a sign-in link to sam@example.com.' },
  success: { title: 'Password changed', message: 'Other devices were signed out.' },
  warning: { title: 'Recovery codes running low', message: 'You have 2 codes left.' },
  critical: { title: 'Sign-in failed', message: 'These details do not match our records.' },
};

export default [
  defineGallery({
    name: 'Banner',
    options: Banner.options,
    render: ({ tone }) => (
      <Banner tone={tone} title={samples[tone].title}>
        {samples[tone].message}
      </Banner>
    ),
    extras: [
      {
        label: 'With an action',
        render: () => (
          <Banner tone="warning" title="Two-factor sign-in is off" action={<Button variant="plain">Turn on</Button>}>
            Add a second step so a stolen password is not enough.
          </Banner>
        ),
      },
      { label: 'Message only', render: () => <Banner>Changes apply to this device.</Banner> },
    ],
  }),
];
