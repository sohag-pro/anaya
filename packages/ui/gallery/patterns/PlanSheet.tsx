import { Button, List, ListRow, Row, Sheet, Stack, Text } from '@anaya/ui';
import type { NeedsYouItem, PlanTask } from '../content/overview';

export function PlanSheet({
  item,
  tasks,
  isOpen = true,
  onApprove,
  onChange,
  onCancel,
}: {
  item: NeedsYouItem;
  tasks: PlanTask[];
  isOpen?: boolean;
  onApprove(): void;
  onChange(): void;
  /** Also runs on Escape and on a click on the scrim. */
  onCancel(): void;
}) {
  return (
    <Sheet
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={`Plan for ${item.subject ?? item.title}`}
      footer={
        <Row controls wrap justify="end">
          <Button variant="plain" onPress={onCancel}>Cancel</Button>
          <Button onPress={onChange}>Ask for changes</Button>
          <Button variant="primary" onPress={onApprove}>Approve and start</Button>
        </Row>
      }
    >
      <Stack>
        <List>
          {tasks.map((task) => (
            <ListRow key={task.id} title={task.title} subtitle={task.repo} />
          ))}
        </List>
        {item.estimate ? <Text variant="footnote" color="secondary">{item.estimate}</Text> : null}
      </Stack>
    </Sheet>
  );
}
