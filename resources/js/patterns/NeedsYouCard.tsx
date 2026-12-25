import { Button, Card, CardHeader, Row, Symbol, Text } from '@anaya/ui';
import type { IconName, SymbolHue } from '@anaya/ui';

export interface NeedsYouCardProps {
  icon: IconName;
  hue: SymbolHue;
  title: string;
  detail: string;
  action: string;
  onAction(): void;
}

/** One thing that waits on the owner, with the action that settles it. */
export function NeedsYouCard({ icon, hue, title, detail, action, onAction }: NeedsYouCardProps) {
  return (
    <Card>
      <Row>
        <Symbol icon={icon} hue={hue} />
      </Row>
      <CardHeader title={title} level={3} />
      <Text as="p" variant="subheadline" color="secondary">
        {detail}
      </Text>
      <Row controls wrap>
        <Button variant="tinted" onPress={onAction}>
          {action}
        </Button>
      </Row>
    </Card>
  );
}
