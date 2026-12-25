import { defineGallery } from '../../gallery';
import { Stack } from '../../layout/Stack';
import { Switch } from './Switch';

export default [
  defineGallery({
    name: 'Switch',
    options: Switch.options,
    render: () => (
      <Stack gap="2xs">
        <Switch>Show badges in the sidebar</Switch>
        <Switch defaultSelected>Play a sound for new messages</Switch>
      </Stack>
    ),
    extras: [
      {
        label: 'With a description',
        render: () => (
          <Switch defaultSelected description="Anaya asks for a code from your authenticator app at each sign-in.">
            Require a code at sign-in
          </Switch>
        ),
      },
      { label: 'Invalid', render: () => <Switch errorMessage="Turn this on to keep backups.">Back up every night</Switch> },
      {
        label: 'Disabled',
        render: () => (
          <Stack gap="2xs">
            <Switch isDisabled>Share usage data</Switch>
            <Switch isDisabled defaultSelected>
              Keep me signed in
            </Switch>
          </Stack>
        ),
      },
    ],
  }),
];
