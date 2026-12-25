import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Text,
  Timeline,
} from '@anaya/ui';
import {
  actions,
  bySeverity,
  findingLine,
  formatTokens,
  runLabel,
  runLine,
  runTone,
  severityLabel,
  severityTone,
  statusLabel,
  statusTone,
  totals,
  type Finding,
  type Review,
  type ReviewStatus,
  type Run,
} from '@/domain/reviews';
import { formatUsd } from '@/domain/claude';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Triage {
  summary: string;
  fallback: boolean;
  confidence: string | null;
  reasons: { name: string; reason: string | null }[];
}

interface Stage {
  status: ReviewStatus;
  at: string;
  note?: string;
}

interface Preview {
  event: 'COMMENT' | 'REQUEST_CHANGES' | 'APPROVE';
  inline: number;
  text: string;
}

interface Props {
  review: Review;
  findings: Finding[];
  runs: Run[];
  triage: Triage | null;
  timeline: Stage[];
  preview: Preview;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function ReviewShow() {
  useLive(['reviews']);
  const { review, findings, runs, triage, timeline, preview, status, error } = usePage<Props>().props;
  const [previewing, setPreviewing] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const can = actions(review, runs);
  const sum = totals(runs);
  const label = `${review.repo}#${review.number}`;
  const act = (action: string, url = `/reviews/${review.id}/${action}`) => {
    setBusy(action);
    router.post(url, {}, { ...keep, onFinish: () => setBusy(null) });
  };

  return (
    <Page width="readable">
      <Head title={review.title || label} />
      <PageHeader
        title={review.title || label}
        subtitle={`${label} · ${review.headRef} into ${review.baseRef}${review.author ? ` · ${review.author}` : ''}`}
        actions={
          <Row gap="sm" align="center">
            {can.approve ? (
              <Button variant="primary" isPending={busy === 'approve'} onPress={() => act('approve')}>
                Approve
              </Button>
            ) : null}
            {can.post ? (
              <Button variant="primary" icon="arrow-up-right" isPending={busy === 'post'} onPress={() => setPreviewing(true)}>
                Post
              </Button>
            ) : null}
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`More for ${label}`} />
              <Menu>
                <MenuItem id="github" label="Open on GitHub" icon="arrow-up-right" onAction={() => window.open(review.url, '_blank', 'noopener')} />
                {review.postedUrl ? (
                  <MenuItem id="posted" label="Open the posted review" icon="arrow-up-right" onAction={() => window.open(review.postedUrl ?? '', '_blank', 'noopener')} />
                ) : null}
                {can.retry ? <MenuItem id="retry" label="Run the failed parts again" icon="refresh" onAction={() => act('retry', `/reviews/${review.id}/retry`)} /> : null}
                {can.abort ? <MenuItem id="abort" label="Stop" onAction={() => act('abort')} /> : null}
                {can.discard ? <MenuItem id="discard" label="Discard" destructive onAction={() => act('discard')} /> : null}
                <MenuItem id="all" label="All reviews" icon="reviews" onAction={() => router.visit('/reviews')} />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {review.error ? <Banner tone="critical">{review.error}</Banner> : null}
        {review.status === 'awaiting_approval' ? (
          <Banner tone="warning" title="Waiting for your approval">
            Nothing has been sent to Claude yet. Approve to start the review, or discard it.
          </Banner>
        ) : null}
        {review.status === 'waiting' && review.heldUntil ? (
          <Banner tone="info" title="Waiting for Claude">
            {`Claude's plan limit is close, so this picks up again ${formatRelative(review.heldUntil)}.`}
          </Banner>
        ) : null}

        <Stack gap="xs">
          <Row gap="sm" align="center" wrap>
            <StatusLabel tone={statusTone(review.status)} label={statusLabel[review.status]} />
            <Text variant="footnote" color="secondary">
              {`${review.changedFiles === 1 ? '1 file' : `${review.changedFiles} files`}, +${review.additions} -${review.deletions}`}
            </Text>
            {sum.costUsd > 0 ? (
              <Text variant="footnote" color="secondary">
                {`${formatUsd(sum.costUsd)} · ${formatTokens(sum.inputTokens)} in, ${formatTokens(sum.outputTokens)} out`}
              </Text>
            ) : null}
          </Row>
          {review.postedAt ? (
            <Text variant="footnote" color="secondary">{`Posted ${formatRelative(review.postedAt)}`}</Text>
          ) : null}
        </Stack>

        {review.summary ? (
          <Section title="Summary">
            <Prose>{review.summary}</Prose>
          </Section>
        ) : null}

        <Findings review={review} findings={findings} canFlip={can.flip} />

        {triage ? (
          <Section title="Specialists picked">
            <Stack gap="sm">
              <Text color="secondary">
                {triage.fallback ? 'Triage did not answer, so every specialist that is on ran.' : triage.summary}
              </Text>
              {!triage.fallback && triage.reasons.length ? (
                <List>
                  {triage.reasons.map((reason) => (
                    <ListRow key={reason.name} title={reason.name} subtitle={reason.reason ?? undefined} />
                  ))}
                </List>
              ) : null}
            </Stack>
          </Section>
        ) : null}

        <Runs review={review} runs={runs} />

        {timeline.length ? (
          <Section title="Timeline">
            <Timeline
              events={timeline.map((stage, index) => ({
                id: String(index),
                title: stage.note ? `${statusLabel[stage.status]}: ${stage.note}` : statusLabel[stage.status],
                when: formatDateTime(stage.at),
                hue: statusTone(stage.status) === 'critical' ? 'red' : statusTone(stage.status) === 'success' ? 'green' : 'gray',
              }))}
            />
          </Section>
        ) : null}
      </Stack>
      <Sheet isOpen={previewing} onOpenChange={setPreviewing} title="Post to GitHub">
        <Stack gap="lg">
          <Text>
            {`${preview.event === 'REQUEST_CHANGES' ? 'Requests changes' : 'Comments'} on ${label}`}
            {preview.inline ? `, with ${preview.inline === 1 ? '1 comment' : `${preview.inline} comments`} on lines.` : '.'}
          </Text>
          <Prose mono>{preview.text}</Prose>
          <Row gap="sm" align="center" justify="end">
            <Button variant="plain" onPress={() => setPreviewing(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              isPending={busy === 'post'}
              onPress={() => {
                setPreviewing(false);
                act('post');
              }}
            >
              Post review
            </Button>
          </Row>
        </Stack>
      </Sheet>
    </Page>
  );
}

function Findings({ review, findings, canFlip }: { review: Review; findings: Finding[]; canFlip: boolean }) {
  if (!findings.length) {
    const done = ['ready', 'posting', 'posted'].includes(review.status);
    return (
      <Section title="Findings" count={0}>
        <Text color="secondary">{done ? 'The specialists found nothing worth raising.' : 'Findings show up here as the specialists finish.'}</Text>
      </Section>
    );
  }
  const flip = (finding: Finding) =>
    router.post(`/reviews/${review.id}/findings/${finding.id}/flip`, {}, keep);
  return (
    <>
      {bySeverity(findings).map((group) => (
        <Section key={group.severity} title={severityLabel[group.severity]} count={group.findings.length}>
          <List>
            {group.findings.map((finding) => (
              <ListRow
                key={finding.id}
                title={finding.title}
                subtitle={
                  <Stack gap="xs">
                    <Text variant="footnote" color="secondary">
                      {findingLine(finding)}
                    </Text>
                    <Text variant="footnote">{finding.message}</Text>
                  </Stack>
                }
                trailing={
                  canFlip && finding.severity !== 'info' ? (
                    <Switch isSelected={finding.included} onChange={() => flip(finding)}>
                      Post
                    </Switch>
                  ) : (
                    <StatusLabel tone={severityTone[finding.severity]} label={severityLabel[finding.severity]} />
                  )
                }
              />
            ))}
          </List>
        </Section>
      ))}
    </>
  );
}

function Runs({ review, runs }: { review: Review; runs: Run[] }) {
  if (!runs.length) return null;
  const retry = (run: Run) => router.post(`/reviews/${review.id}/runs/${run.id}/retry`, {}, keep);
  const retryable = ['ready', 'failed', 'aborted'].includes(review.status);
  return (
    <Section title="Runs" count={runs.length}>
      <List>
        {runs.map((run) => (
          <ListRow
            key={run.id}
            title={run.name}
            subtitle={
              <Stack gap="xs">
                {runLine(run) ? (
                  <Text variant="footnote" color="secondary">
                    {runLine(run)}
                  </Text>
                ) : null}
                {run.error ? <Text variant="footnote">{run.error}</Text> : null}
              </Stack>
            }
            trailing={
              <Row gap="sm" align="center">
                <StatusLabel tone={runTone[run.status]} label={runLabel[run.status]} />
                {retryable && run.kind === 'specialist' && ['failed', 'partial', 'aborted'].includes(run.status) ? (
                  <Button variant="plain" size="sm" icon="refresh" label={`Run ${run.name} again`} onPress={() => retry(run)} />
                ) : null}
              </Row>
            }
          />
        ))}
      </List>
    </Section>
  );
}
