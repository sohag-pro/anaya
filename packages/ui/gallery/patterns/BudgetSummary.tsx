import { Icon, List, ListRow, Meter, Row, Stack, StatusLabel, Text } from '@anaya/ui';
import type { BudgetMonth } from '../content/overview';

export function BudgetSummary({ month, onReview = () => {} }: { month: BudgetMonth; onReview?(): void }) {
  // The app's formatter module takes this over at step 4 (§5.12).
  const money = (value: number) => `${month.currency}${value.toLocaleString('en-US')}`;
  return (
    <Stack>
      <Row align="baseline" wrap>
        <Text variant="large-title" numeric>{money(month.spent)}</Text>
        <Text variant="subheadline" color="secondary">of a {money(month.budget)} budget</Text>
      </Row>
      <Meter label="Budget spent" segments={month.segments} max={month.budget} />
      <Row gap="md" wrap>
        {month.segments.map((segment) => (
          <StatusLabel key={segment.label} hue={segment.hue} label={`${segment.label} ${money(segment.value)}`} />
        ))}
      </Row>
      <List>
        <ListRow
          title={`${month.reviewCount} expenses to review`}
          subtitle="Parsed from bank SMS"
          trailing={<Icon name="chevron-right" />}
          onPress={onReview}
        />
      </List>
    </Stack>
  );
}
