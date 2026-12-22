import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { Text } from '../Text/Text';
import { AppShell } from './AppShell';

// A page holds one AppShell, so this entry has no option grid: two shells in one gallery page would fight
// over the overlay hosts. The density prop is pinned by AppShell.test.tsx, and screens force it with defineScreen.
export default [
  defineGallery({
    name: 'AppShell',
    options: AppShell.options,
    onBackdrop: true,
    render: () => (
      <AppShell
        sidebar={
          <Card as="div">
            <Text>Sidebar</Text>
          </Card>
        }
        toolbar={
          <Card as="div">
            <Text>Toolbar</Text>
          </Card>
        }
        tabBar={
          <Card as="div">
            <Text>Tab bar</Text>
          </Card>
        }
      >
        <Text>The page scrolls under the floating chrome.</Text>
      </AppShell>
    ),
  }),
];
