import { List, ListRow, Meter, Stack, Text } from '@anaya/ui';
import { budgetLine, budgetTone, type Budget } from '../domain/money';

/** Each budgeted category with a meter, what is left and the share spent. */
export function BudgetList({ budgets, onPick }: { budgets: Budget[]; onPick: (id: number) => void }) {
  return (
    <List>
      {budgets.map((budget) => (
        <ListRow
          key={budget.categoryId}
          title={budget.name}
          subtitle={
            <Stack gap="xs">
              <Meter
                label={`${budget.name} budget`}
                max={budget.budget}
                segments={[
                  { label: 'Spent', value: Math.min(budget.spent, budget.budget), tone: budgetTone[budget.state] },
                ]}
              />
              <Text variant="footnote" color="secondary">
                {budgetLine(budget)}
              </Text>
            </Stack>
          }
          trailing={
            <Text
              variant="headline"
              color={budget.state === 'ok' ? 'primary' : budget.state === 'warn' ? 'warning' : 'critical'}
            >
              {`${budget.percent}%`}
            </Text>
          }
          onPress={() => onPick(budget.categoryId)}
        />
      ))}
    </List>
  );
}
