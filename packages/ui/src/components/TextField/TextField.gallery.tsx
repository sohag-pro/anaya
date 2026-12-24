import { defineGallery } from '../../gallery';
import { TextField, type TextFieldType } from './TextField';

const samples: Record<TextFieldType, { label: string; placeholder: string; autoComplete: string }> = {
  text: { label: 'Name', placeholder: 'Sam Rivera', autoComplete: 'name' },
  email: { label: 'Email', placeholder: 'sam@example.com', autoComplete: 'username' },
  password: { label: 'Password', placeholder: 'At least 12 characters', autoComplete: 'current-password' },
  tel: { label: 'Phone', placeholder: '555 0142', autoComplete: 'tel' },
  url: { label: 'Website', placeholder: 'https://example.com', autoComplete: 'url' },
};

export default [
  defineGallery({
    name: 'TextField',
    options: TextField.options,
    render: ({ type }) => <TextField type={type} {...samples[type]} />,
    extras: [
      {
        label: 'With a description',
        render: () => (
          <TextField
            label="Verification code"
            description="Enter the 6 digit code from your authenticator app."
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={6}
          />
        ),
      },
      {
        label: 'Invalid',
        render: () => <TextField label="Email" type="email" defaultValue="sam@" errorMessage="Enter a full email address." />,
      },
      {
        label: 'Disabled',
        render: () => <TextField label="Email" type="email" defaultValue="sam@example.com" isDisabled />,
      },
    ],
  }),
];
