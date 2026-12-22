import { Columns, Stack, Text } from '@anaya/ui';
import type { ScreenEntry } from '@anaya/ui/gallery';
import { readState, writeState, type GalleryState } from './url';

/** One screen at both viewports: side by side when there is room, stacked when there is not. */
export function ScreenPage({ entry, settings = readState('') }: { entry: ScreenEntry; settings?: GalleryState }) {
  // The phone view is this same page in an iframe, so its viewport is the phone's.
  const source = writeState({ ...settings, screen: entry.name, viewport: 'compact', embed: false });
  return (
    <Stack gap="lg">
      <Text variant="title-2" as="h2">
        {entry.name}
      </Text>
      <Columns ratio="2:1">
        <Stack gap="sm">
          <Text variant="title-3" as="h3">
            Regular
          </Text>
          {entry.render('regular')}
        </Stack>
        <Stack gap="sm" align="start">
          <Text variant="title-3" as="h3">
            Compact
          </Text>
          <iframe title={`${entry.name} compact`} src={source} width={390} height={844} frameBorder={0} />
        </Stack>
      </Columns>
    </Stack>
  );
}
