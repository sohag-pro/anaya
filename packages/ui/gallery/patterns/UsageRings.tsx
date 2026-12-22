import { Grid, List, ListRow, ProgressRing, Stack, Text, type SymbolHue } from '@anaya/ui';
import type { UsageSession } from '../content/overview';

export function UsageRings({ session }: { session: UsageSession }) {
  const rings: { label: string; value: number; hue: SymbolHue; note?: string }[] = [
    { label: 'Current session', value: session.current.value, hue: 'blue', note: `Resets in ${session.current.resetsIn}` },
    { label: 'This week, all models', value: session.week.value, hue: 'teal', note: `Resets ${session.week.resetsAt}` },
    { label: 'This week, Opus', value: session.weekOpus.value, hue: 'purple' },
  ];
  return (
    <Stack>
      <Grid min="sm">
        {rings.map((ring) => (
          <Stack key={ring.label} gap="xs" align="center">
            <ProgressRing label={ring.label} value={ring.value} max={100} caption={`${ring.value}%`} hue={ring.hue} />
            <Text variant="footnote">{ring.label}</Text>
            {ring.note ? <Text variant="caption" color="secondary">{ring.note}</Text> : null}
          </Stack>
        ))}
      </Grid>
      <List>
        <ListRow title={session.billing} />
      </List>
    </Stack>
  );
}
