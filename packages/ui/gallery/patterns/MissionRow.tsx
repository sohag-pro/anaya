import { ListRow, ProgressBar, Row, Stack, StatusLabel, Symbol, Text } from '@anaya/ui';
import type { Mission } from '../content/overview';

/** A row of a `List`. It is always a button, so a mission can be opened. */
export function MissionRow({ mission, onPress = () => {} }: { mission: Mission; onPress?(): void }) {
  return (
    <ListRow
      leading={<Symbol icon="missions" hue={mission.hue} />}
      title={mission.title}
      subtitle={
        <Stack gap="xs">
          <Text variant="footnote" color="secondary">{mission.repo}</Text>
          <Row gap="sm" wrap>
            <StatusLabel label={mission.stage} hue={mission.hue} live={mission.live} />
            <Text variant="footnote" color="secondary">{mission.detail}</Text>
          </Row>
          <ProgressBar label={mission.title} value={mission.progress} max={100} hue={mission.hue} />
        </Stack>
      }
      trailing={<Text variant="footnote" color="secondary" numeric>{mission.elapsed}</Text>}
      onPress={onPress}
    />
  );
}
