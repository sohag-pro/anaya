import { defineScreen } from '../../src/gallery';
import { AppShell, Card, Text } from '../../src/index';

/** Stands in for a real screen, so the plumbing is tested whatever gallery/screens/ holds. */
export const fixtureScreen = defineScreen({
  name: 'Fixture screen',
  render: (viewport) => (
    <AppShell
      density={viewport}
      tabBar={
        <Card as="div">
          <Text>Tab bar</Text>
        </Card>
      }
    >
      <Text as="h1">Fixture content</Text>
    </AppShell>
  ),
});
