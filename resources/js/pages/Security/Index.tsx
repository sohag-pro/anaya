import { useEffect, useRef, useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Icon,
  Link,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Row,
  Section,
  Stack,
  StatusLabel,
  Symbol,
  Text,
} from '@anaya/ui';
import {
  boardState,
  countsLine,
  coverageLabel,
  coverageLine,
  coverageOf,
  coverageTone,
  filterQuery,
  hasFilters,
  severityHue,
  severityLabel,
  severityTone,
  worst,
  type Coverage,
  type Counts,
  type Filters,
  type RepoCard,
  type RepoSummary,
} from '@/domain/security';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { SecurityFilterBar, SecurityStrip } from '@/patterns/SecurityFilters';

interface Props {
  enabled: boolean;
  filters: Filters;
  strip: Counts;
  coverage: Partial<Record<Coverage | 'unscanned', number>>;
  watched: number;
  repositories: RepoCard[];
  alsoMatching: RepoSummary[];
  lastScanAt: string | null;
  githubError: string | null;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

function visit(filters: Filters, change: Partial<Filters>) {
  const query = Object.fromEntries(Object.entries(filterQuery(filters, change)).filter(([, value]) => value !== undefined));
  router.get('/security', query, { ...keep, replace: true });
}

export default function SecurityIndex() {
  useLive(['security']);
  const props = usePage<Props>().props;
  const { enabled, filters, strip, repositories, alsoMatching, status, error, githubError } = props;
  const [search, setSearch] = useState(filters.q);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => {
    if (timer.current) clearTimeout(timer.current);
  }, []);
  const change = (next: Partial<Filters>) => {
    if (next.q !== undefined) {
      setSearch(next.q);
      if (timer.current) clearTimeout(timer.current);
      const q = next.q;
      timer.current = setTimeout(() => visit(filters, { q }), 300);
      return;
    }
    visit({ ...filters, q: search }, next);
  };
  const headline = boardState(strip);
  const back = filterQuery({ ...filters, q: '' });
  const repoHref = (id: number) => {
    const query = new URLSearchParams(
      Object.entries(back).filter((entry): entry is [string, string] => entry[1] !== undefined),
    ).toString();
    return `/security/${id}${query ? `?${query}` : ''}`;
  };

  return (
    <Page>
      <Head title="Security" />
      <PageHeader
        title="Security"
        subtitle="Vulnerable dependencies Dependabot reports in your repositories, worst first."
        actions={
          <Row gap="sm" align="center">
            <StatusLabel tone={headline.tone} label={headline.label} />
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label="More for Security" />
              <Menu>
                <MenuItem
                  id="scan"
                  label="Scan every repository"
                  icon="refresh"
                  onAction={() => router.post('/settings/vulnerabilities/scan', {}, keep)}
                />
                <MenuItem
                  id="settings"
                  label="Scans and alerts"
                  icon="settings"
                  onAction={() => router.visit('/settings/vulnerabilities')}
                />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {!enabled ? (
          <Banner tone="warning" title="Scans are off" action={<Link href="/settings/vulnerabilities">Turn them on</Link>}>
            The board shows what the last scans found. Nothing new is read until scans are on.
          </Banner>
        ) : null}
        {githubError ? (
          <Banner tone="warning" title="GitHub needs a look" action={<Link href="/settings/github">Open GitHub settings</Link>}>
            {githubError}
          </Banner>
        ) : null}
        <SecurityStrip counts={strip} />
        <Text variant="footnote" color="secondary">
          {[
            coverageLine(props.coverage),
            props.lastScanAt ? `Last scan ${formatRelative(props.lastScanAt)}` : 'Never scanned',
          ].join(' · ')}
        </Text>
        <Section title="Repositories" count={repositories.length}>
          <Stack gap="lg">
            <SecurityFilterBar filters={{ ...filters, q: search }} onChange={change} search />
            {repositories.length ? (
              <List>
                {repositories.map((repo) => {
                  const top = worst(repo.counts);
                  const coverage = coverageOf(repo.coverage);
                  return (
                    <ListRow
                      key={repo.id}
                      leading={<Symbol icon="security" hue={top === 'kev' ? 'red' : top ? severityHue[top] : 'gray'} />}
                      title={repo.fullName}
                      subtitle={
                        <Stack gap="xs">
                          <Text variant="footnote">{countsLine(repo.counts)}</Text>
                          <Text variant="footnote" color="secondary">
                            {[
                              coverageLabel[coverage],
                              repo.lastSeenAt ? `Seen ${formatRelative(repo.lastSeenAt)}` : null,
                            ]
                              .filter(Boolean)
                              .join(' · ')}
                          </Text>
                        </Stack>
                      }
                      trailing={
                        <Row gap="sm" align="center">
                          {top === 'kev' ? (
                            <StatusLabel tone="critical" label="Exploited" />
                          ) : top ? (
                            <StatusLabel tone={severityTone[top]} label={severityLabel[top]} />
                          ) : null}
                          <Icon name="chevron-right" />
                        </Row>
                      }
                      onPress={() => router.visit(repoHref(repo.id))}
                    />
                  );
                })}
              </List>
            ) : (
              <Text color="secondary">
                {props.watched === 0
                  ? 'No repositories watched yet. Add them under Repositories, then scan.'
                  : filters.q
                    ? `No alerts match "${filters.q}".`
                    : hasFilters(filters)
                      ? 'No alerts match these filters. Reset them to widen the view.'
                      : 'No open vulnerabilities. Every repository is clear.'}
              </Text>
            )}
            {alsoMatching.length ? (
              <Stack gap="sm">
                <Text variant="footnote" color="secondary">
                  Also matching, with nothing in this view
                </Text>
                <List>
                  {alsoMatching.map((repo) => {
                    const coverage = coverageOf(repo.coverage);
                    return (
                      <ListRow
                        key={repo.id}
                        leading={<Symbol icon="branch" hue="gray" />}
                        title={repo.fullName}
                        trailing={
                          <Row gap="sm" align="center">
                            <StatusLabel tone={coverageTone[coverage]} label={coverageLabel[coverage]} />
                            <Icon name="chevron-right" />
                          </Row>
                        }
                        onPress={() => router.visit(`/security/${repo.id}`)}
                      />
                    );
                  })}
                </List>
              </Stack>
            ) : null}
          </Stack>
        </Section>
      </Stack>
    </Page>
  );
}
