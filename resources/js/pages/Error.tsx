import { Page, Stack, Text } from '@anaya/ui';

interface Props {
  error: {
    status: number;
    message: string;
  };
}

export default function Error({ error }: Props) {
  return (
    <Page>
      <Stack gap="sm">
        <Text variant="large-title">{error.status}</Text>
        <Text color="secondary">{error.message}</Text>
      </Stack>
    </Page>
  );
}
