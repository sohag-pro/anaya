import { Head, router, usePage } from '@inertiajs/react';
import {
  Card,
  Carousel,
  Columns,
  Dot,
  Grid,
  Icon,
  Link,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  Section,
  Stack,
  Symbol,
  Text,
  Tile,
  useShell,
} from '@anaya/ui';
import type { CalendarItem } from '@/domain/calendar';
import { modules } from '@/domain/modules';
import { changeLine, type Budget, type Summary } from '@/domain/money';
import {
  firstName,
  glanceTone,
  greeting,
  localHour,
  overviewSubtitle,
  type Glance,
  type Need,
} from '@/domain/overview';
import { formatLongDay, formatMoney } from '@/lib/format';
import { BudgetList } from '@/patterns/BudgetList';
import { CalendarItems } from '@/patterns/CalendarItems';
import { NeedsYouCard } from '@/patterns/NeedsYouCard';
import { useLive } from '@/lib/live';

interface Props {
  now: string;
  timezone: string;
  name: string;
  needs: Need[];
  today: CalendarItem[];
  money: Summary;
  budgets: Budget[];
  home: Glance[];
  [key: string]: unknown;
}

const moduleFor = (id: string) => modules.find((module) => module.id === id) ?? modules[0]!;

export default function Home() {
  useLive(['tasks', 'calendar', 'money', 'mail', 'notes', 'people', 'power', 'internet', 'car', 'server', 'services', 'backups', 'tick']);
  const { now, timezone, name, needs, today, money, budgets, home } = usePage<Props>().props;
  const compact = useShell().densityComputed === 'compact';
  const hello = name ? `${greeting(localHour(new Date(now), timezone))}, ${firstName(name)}` : 'Overview';
  const cards = needs.map((need) => {
    const module = moduleFor(need.module);
    return (
      <NeedsYouCard
        key={need.id}
        icon={module.icon}
        hue={module.hue}
        title={need.title}
        detail={need.detail}
        action={need.action}
        onAction={() => router.visit(need.href)}
      />
    );
  });
  // Busiest budgets first, so the card shows what is closest to its limit.
  const tightest = [...budgets].sort((a, b) => b.percent - a.percent).slice(0, 3);

  return (
    <Page>
      <Head title="Overview" />
      <PageHeader title={hello} subtitle={overviewSubtitle(formatLongDay(now, timezone), needs.length)} />
      <Stack gap="section">
        {needs.length ? (
          <Section title="Needs you" count={needs.length}>
            {compact ? <Carousel ariaLabel="Needs you">{cards}</Carousel> : <Grid min="md">{cards}</Grid>}
          </Section>
        ) : null}
        <Columns ratio="3:2">
          <Section title="Today" count={today.length || undefined}>
            <Card as="div">
              {today.length ? (
                <CalendarItems items={today} timezone={timezone} />
              ) : (
                <Text color="secondary">
                  Nothing planned for today. <Link href="/calendar">Open Calendar</Link>
                </Text>
              )}
            </Card>
          </Section>
          <Section title="Money">
            <Card as="div">
              <Stack>
                <Row align="baseline" wrap>
                  <Text variant="large-title" numeric>
                    {formatMoney(money.month)}
                  </Text>
                  <Text variant="subheadline" color="secondary">
                    spent this month
                  </Text>
                </Row>
                {changeLine(money) ? (
                  <Text variant="footnote" color="secondary">
                    {changeLine(money)}
                  </Text>
                ) : null}
                {tightest.length ? (
                  <BudgetList budgets={tightest} onPick={(id) => router.visit(`/money?category=${id}`)} />
                ) : null}
                <List>
                  <ListRow
                    title={money.pending ? `${money.pending} to review` : 'Open Money'}
                    subtitle={money.pending ? 'Read from bank messages' : undefined}
                    trailing={<Icon name="chevron-right" />}
                    onPress={() => router.visit('/money')}
                  />
                </List>
              </Stack>
            </Card>
          </Section>
        </Columns>
        <Section title="Home">
          <Grid min={compact ? 'sm' : 'md'}>
            {home.map((glance) => {
              const module = moduleFor(glance.id);
              return (
                <Tile
                  key={glance.id}
                  href={module.route}
                  symbol={<Symbol icon={module.icon} hue={module.hue} />}
                  label={module.label}
                  value={glance.value}
                  status={<Dot tone={glanceTone[glance.state]} />}
                  detail={glance.detail || undefined}
                />
              );
            })}
          </Grid>
        </Section>
      </Stack>
    </Page>
  );
}
