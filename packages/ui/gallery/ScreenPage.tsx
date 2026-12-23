import { Stack, Text } from '@anaya/ui';
import type { ScreenEntry } from '@anaya/ui/gallery';
import { readState, writeState, type GalleryState } from './url';

/** One screen at both viewports, stacked: the regular view takes the full width, and the phone frame never overflows. */
export function ScreenPage({ entry, settings = readState('') }: { entry: ScreenEntry; settings?: GalleryState }) {
  // The phone view is this same page in an iframe, so its viewport is the phone's.
  // Compact preview routes by screen + viewport, not embed.
  const source = writeState({ ...settings, screen: entry.name, viewport: 'compact', embed: false });
  return (
    <Stack gap="lg">
      <Text variant="title-2" as="h2">
        {entry.name}
      </Text>
      <Stack gap="sm">
        <Text variant="title-3" as="h2">
          Regular
        </Text>
        {entry.render('regular')}
      </Stack>
      <Stack gap="sm" align="start">
        <Text variant="title-3" as="h2">
          Compact
        </Text>
        <iframe title={`${entry.name} compact`} src={source} width={390} height={844} frameBorder={0} />
      </Stack>
    </Stack>
  );
}
