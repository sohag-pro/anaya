import {
  AppShell, Badge, Button, Card, Carousel, Columns, List, ListRow, Page, PageHeader, ScrollEdge, SearchField, Section,
  Sidebar, SidebarGroup, SidebarItem, Stack, Symbol, Tab, TabBar, Text, Toolbar,
} from '@anaya/ui';
import { defineScreen, type ScreenViewport } from '@anaya/ui/gallery';
import { useState } from 'react';
import { modules, type Module } from '../content/modules';
import {
  activityItems, brand, budgetMonth, homeTileRows, missions, needsYouItems, overviewHeader, planTasks, securityNotes, todayItems, usageSession,
  type NeedsYouItem,
} from '../content/overview';
import { ActivityList } from '../patterns/ActivityList';
import { BudgetSummary } from '../patterns/BudgetSummary';
import { HomeTiles } from '../patterns/HomeTiles';
import { MissionRow } from '../patterns/MissionRow';
import { NeedsYouCard } from '../patterns/NeedsYouCard';
import { PlanSheet } from '../patterns/PlanSheet';
import { TodayList } from '../patterns/TodayList';
import { UsageRings } from '../patterns/UsageRings';

const badge = (module: Module) => (module.badge ? <Badge>{module.badge}</Badge> : undefined);
// Fragment links keep a click inside the gallery: there are no routes here.
const href = (module: Module) => `#${module.id}`;

function sidebarGroup(key: string, members: Module[], label?: string) {
  return (
    <SidebarGroup key={key} label={label}>
      {members.map((module) => (
        <SidebarItem key={module.id} id={module.id} icon={module.icon} label={module.label} href={href(module)} badge={badge(module)} />
      ))}
    </SidebarGroup>
  );
}

const ungrouped = modules.filter((module) => !module.group);
const sidebar = (
  <Sidebar
    brand={<Text variant="headline">{brand}</Text>}
    currentItemId="overview"
    items={
      <>
        {sidebarGroup('top', ungrouped.filter((module) => module.id !== 'settings'))}
        {(['Engineering', 'Life', 'Home'] as const).map((group) =>
          sidebarGroup(group, modules.filter((module) => module.group === group), group),
        )}
        {sidebarGroup('bottom', ungrouped.filter((module) => module.id === 'settings'))}
      </>
    }
  />
);

const tabBar = (
  <TabBar
    currentItemId="overview"
    items={
      <>
        {['overview', 'inbox', 'missions', 'assistant'].map((id) => {
          const module = modules.find((candidate) => candidate.id === id)!;
          // Round 1 badges only Inbox on the phone.
          return <Tab key={id} id={id} icon={module.icon} label={module.label} href={href(module)} badge={id === 'inbox' ? badge(module) : undefined} />;
        })}
        <Tab id="more" icon="ellipsis" label="More" href="#more" />
      </>
    }
  />
);

function toolbar(viewport: ScreenViewport) {
  return (
    <Toolbar>
      {/* On regular the capsule already blurs, so the field inside it does not (§5.3). Compact needs the glass circle. */}
      <SearchField variant={viewport === 'regular' ? 'inline' : 'glass'} aria-label="Search" placeholder="Search" />
      {viewport === 'regular' ? (
        <>
          <Button variant="primary" size="lg" icon="plus">New</Button>
          <Button variant="glass" size="lg" icon="ellipsis" label="More" />
        </>
      ) : (
        // More is a tab here, so the header keeps only the circles.
        <Button variant="primary" size="lg" icon="plus" label="New" />
      )}
    </Toolbar>
  );
}

function OverviewScreen({ viewport }: { viewport: ScreenViewport }) {
  const [planOpen, setPlanOpen] = useState(false);
  // Closing keeps the item, so the sheet does not change its content on the way out.
  const [planItem, setPlanItem] = useState<NeedsYouItem>(needsYouItems[0]!);
  const openPlan = (item: NeedsYouItem) => {
    setPlanItem(item);
    setPlanOpen(true);
  };
  const closePlan = () => setPlanOpen(false);
  const cards = needsYouItems.map((item) => (
    <NeedsYouCard key={item.id} item={item} onPrimary={item.subject ? () => openPlan(item) : undefined} />
  ));
  return (
    <AppShell
      density={viewport}
      sidebar={viewport === 'regular' ? sidebar : undefined}
      toolbar={toolbar(viewport)}
      tabBar={viewport === 'compact' ? tabBar : undefined}
    >
      <ScrollEdge />
      <Page>
        <Stack gap="section">
          <PageHeader title={overviewHeader.title} subtitle={overviewHeader.subtitle} />
          <Section title="Needs you" count={needsYouItems.length}>
            {viewport === 'compact' ? <Carousel ariaLabel="Needs you">{cards}</Carousel> : <Columns ratio="1:1:1">{cards}</Columns>}
          </Section>
          <Columns ratio="3:2">
            <Section title="Missions" count={missions.length}>
              <Card as="div">
                <List>
                  {missions.map((mission) => (
                    <MissionRow key={mission.id} mission={mission} />
                  ))}
                </List>
              </Card>
            </Section>
            <Section title="Claude usage">
              <Card as="div">
                <UsageRings session={usageSession} />
              </Card>
            </Section>
          </Columns>
          <Columns ratio="3:2">
            <Section title="Home">
              <Card as="div">
                <HomeTiles rows={homeTileRows} />
              </Card>
            </Section>
            <Section title="Today">
              <Card as="div">
                <TodayList items={todayItems} />
              </Card>
            </Section>
          </Columns>
          <Columns ratio="3:2">
            <Section title="Money">
              <Card as="div">
                <BudgetSummary month={budgetMonth} />
              </Card>
            </Section>
            <Section title="Security">
              <Card as="div">
                <List>
                  {securityNotes.map((note) => (
                    <ListRow key={note.id} leading={<Symbol icon={note.icon} hue={note.hue} size="sm" />} title={note.title} subtitle={note.detail} />
                  ))}
                </List>
              </Card>
            </Section>
          </Columns>
          <Section title="Recent">
            <Card as="div">
              <ActivityList items={activityItems} />
            </Card>
          </Section>
        </Stack>
      </Page>
      <PlanSheet item={planItem} tasks={planTasks} isOpen={planOpen} onApprove={closePlan} onChange={closePlan} onCancel={closePlan} />
    </AppShell>
  );
}

export default defineScreen({
  name: 'Overview',
  render: (viewport) => <OverviewScreen viewport={viewport} />,
});
