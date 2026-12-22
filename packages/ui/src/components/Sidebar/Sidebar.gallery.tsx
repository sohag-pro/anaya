import { defineGallery } from '../../gallery';
import { Button } from '../Button/Button';
import { Text } from '../Text/Text';
import { Sidebar } from './Sidebar';
import { SidebarGroup } from './SidebarGroup';
import { SidebarItem } from './SidebarItem';

// A page has one sidebar. The extras sit on one gallery page, so each gets its own landmark name.
// The brand slot takes the Logo from the logo files at step 4. Until then the wordmark is text.
const brand = (
  <>
    <Text variant="headline">Anaya</Text>
    <Button variant="glass" size="lg" icon="sidebar" label="Hide sidebar" />
  </>
);

// Badge arrives with Task 18, which swaps this stand-in for it.
const count = (value: string) => <span data-badge>{value}</span>;

export default [
  defineGallery({
    name: 'Sidebar',
    options: Sidebar.options,
    onBackdrop: true,
    render: () => (
      <Sidebar
        brand={brand}
        currentItemId="overview"
        items={
          <>
            <SidebarGroup>
              <SidebarItem id="overview" icon="overview" label="Overview" href="#overview" />
              <SidebarItem id="tasks" icon="tasks" label="Tasks" href="#tasks" badge={count('3')} />
              <SidebarItem id="calendar" icon="calendar" label="Calendar" href="#calendar" />
            </SidebarGroup>
            <SidebarGroup label="Engineering">
              <SidebarItem id="reviews" icon="reviews" label="Reviews" href="#reviews" badge={count('2')} />
              <SidebarItem id="services" icon="services" label="Services" href="#services" />
            </SidebarGroup>
          </>
        }
      />
    ),
    extras: [
      {
        label: 'Brand only',
        render: () => <Sidebar label="Brand only" brand={brand} currentItemId="" items={null} />,
      },
      {
        label: 'Long labels',
        render: () => (
          <Sidebar
            label="Long labels"
            brand={brand}
            currentItemId="reviews"
            items={
              <SidebarGroup>
                <SidebarItem id="reviews" icon="reviews" label="Engineering reviews" href="#reviews" />
                <SidebarItem id="long" icon="notes" label={'Unbroken'.repeat(14)} href="#long" badge={count('12')} />
              </SidebarGroup>
            }
          />
        ),
      },
    ],
  }),
];
