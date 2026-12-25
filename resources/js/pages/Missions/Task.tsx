import { Head, router, usePage } from '@inertiajs/react';
import {
  Button,
  List,
  ListRow,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Stack,
  StatusLabel,
  Text,
  Timeline,
} from '@anaya/ui';
import {
  answerLine,
  memberLabel,
  taskLabel,
  taskLine,
  taskTone,
  testsLine,
  type Campaign,
  type Card,
  type LogEvent,
  type Task,
} from '@/domain/campaigns';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { CampaignCard } from '@/patterns/CampaignCard';

interface Props {
  campaign: Campaign;
  task: Task;
  cards: Card[];
  log: LogEvent[];
  [key: string]: unknown;
}

export default function CampaignTask() {
  useLive(['campaigns']);
  const { campaign, task, cards, log } = usePage<Props>().props;
  const open = cards.filter((card) => card.status === 'open');

  return (
    <Page width="readable">
      <Head title={`${campaign.label} T${task.number}`} />
      <PageHeader
        title={`T${task.number} ${task.title}`}
        subtitle={`${campaign.label} · ${campaign.issueTitle}`}
        actions={
          <Button variant="plain" icon="missions" onPress={() => router.visit(`/campaigns/${campaign.id}`)}>
            Campaign
          </Button>
        }
      />
      <Stack gap="section">
        <Stack gap="xs">
          <Row gap="sm" align="center" wrap>
            <StatusLabel tone={taskTone[task.status]} label={taskLabel[task.status]} />
            <Text variant="footnote" color="secondary">
              {taskLine(task)}
            </Text>
          </Row>
          {task.engineerBranch ? (
            <Text variant="footnote" color="secondary">
              {task.engineerPrNumber
                ? `${task.engineerBranch} · pull request #${task.engineerPrNumber}`
                : task.engineerBranch}
            </Text>
          ) : null}
          {task.lastError ? <Text color="critical">{task.lastError}</Text> : null}
        </Stack>

        {open.map((card) => (
          <CampaignCard
            key={card.id}
            cardId={card.id}
            title={memberLabel[card.author]}
            subtitle={formatRelative(card.createdAt)}
            body={card.body}
            options={card.options}
            recommended={card.recommended}
            isOpen
            footer={answerLine(card)}
          />
        ))}

        <Section title={task.briefVersion > 1 ? `Brief, version ${task.briefVersion}` : 'Brief'}>
          <Stack gap="md">
            <Prose>{task.brief.what}</Prose>
            {task.brief.why ? <Text color="secondary">{task.brief.why}</Text> : null}
            {task.brief.how ? <Prose>{task.brief.how}</Prose> : null}
            {task.scope.length ? (
              <Text variant="footnote" color="secondary">{`May change: ${task.scope.join(', ')}`}</Text>
            ) : null}
          </Stack>
        </Section>

        {task.result ? (
          <Section title="What the engineer did">
            <Stack gap="md">
              <Prose>{task.result.summary}</Prose>
              <Text variant="footnote" color="secondary">
                {testsLine(task.result)}
              </Text>
              {task.result.files.length ? (
                <List>
                  {task.result.files.map((file) => (
                    <ListRow key={file} title={file} />
                  ))}
                </List>
              ) : null}
            </Stack>
          </Section>
        ) : task.lastReport ? (
          <Section title="Last report">
            <Prose>{task.lastReport}</Prose>
          </Section>
        ) : null}

        {task.notes.length ? (
          <Section title="Notes for the next run" count={task.notes.length}>
            <List>
              {task.notes.map((note, index) => (
                <ListRow key={index} title={note.text} subtitle={`${note.kind} · ${formatRelative(note.at)}`} />
              ))}
            </List>
          </Section>
        ) : null}

        {log.length ? (
          <Section title="Activity" count={log.length}>
            <Timeline
              events={log.map((event) => ({
                id: String(event.id),
                title: event.text,
                when: `${memberLabel[event.actor]} · ${formatDateTime(event.at)}`,
                hue: event.problem ? 'red' : 'gray',
              }))}
            />
          </Section>
        ) : null}
      </Stack>
    </Page>
  );
}
