import { Button, Card, CardHeader, Row, Symbol, Text } from '@anaya/ui';
import type { NeedsYouItem } from '../content/overview';

export function NeedsYouCard({ item, onPrimary, onSecondary }: { item: NeedsYouItem; onPrimary?(): void; onSecondary?(): void }) {
  return (
    <Card>
      <Row>
        <Symbol icon={item.icon} hue={item.hue} />
      </Row>
      <CardHeader title={item.title} level={3} />
      <Text as="p" variant="subheadline" color="secondary">{item.detail}</Text>
      <Row controls wrap>
        <Button variant="tinted" onPress={onPrimary}>{item.actions.primary}</Button>
        {item.actions.secondary ? <Button variant="plain" onPress={onSecondary}>{item.actions.secondary}</Button> : null}
      </Row>
    </Card>
  );
}
