import { defineGallery } from '../../gallery';
import { Stack } from '../../layout/Stack';
import { Checkbox } from './Checkbox';

export default [
  defineGallery({
    name: 'Checkbox',
    options: Checkbox.options,
    render: () => (
      <Stack gap="2xs" align="start">
        <Checkbox>Stay signed in</Checkbox>
        <Checkbox defaultSelected>Email me about new sign-ins</Checkbox>
        <Checkbox isIndeterminate>All devices</Checkbox>
      </Stack>
    ),
    extras: [
      { label: 'Invalid', render: () => <Checkbox errorMessage="Confirm that you saved the codes.">I saved my recovery codes</Checkbox> },
      {
        label: 'Disabled',
        render: () => (
          <Checkbox isDisabled defaultSelected>
            Require a code at sign-in
          </Checkbox>
        ),
      },
    ],
  }),
];
