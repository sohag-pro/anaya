import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Card,
  Icon,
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
  Select,
  Stack,
  StatusLabel,
  Text,
  TextArea,
  Timeline,
} from '@anaya/ui';
import {
  actions,
  answerLine,
  feedbackLabel,
  feedbackTone,
  filterLog,
  logGroupLabel,
  logGroups,
  memberLabel,
  overrun,
  pinned,
  spendLine,
  statusLabel,
  statusTone,
  taskLabel,
  taskLine,
  taskTone,
  type Campaign,
  type Card as ChatCard,
  type Feedback,
  type LogEvent,
  type LogGroup,
  type Task,
} from '@/domain/campaigns';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { CampaignCard } from '@/patterns/CampaignCard';

interface Props {
  campaign: Campaign;
  plan: { summary: string; decisions: string[]; notes: string[] } | null;
  tasks: Task[];
  chat: ChatCard[];
  log: LogEvent[];
  feedback: Feedback[];
  status: string | null;
  error: string | null;
  errors: { body?: string };
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;
const CHAT_MAX = 2400;

export default function CampaignShow() {
  useLive(['campaigns']);
  const { campaign, plan, tasks, chat, log, feedback, status, error, errors } = usePage<Props>().props;
  const [busy, setBusy] = useState<string | null>(null);
  const can = actions(campaign);
  const top = pinned(chat);
  const act = (action: string) => {
    setBusy(action);
    router.post(`/campaigns/${campaign.id}/${action}`, {}, { ...keep, onFinish: () => setBusy(null) });
  };
  const open = (url: string) => window.open(url, '_blank', 'noopener');

  return (
    <Page width="readable">
      <Head title={`${campaign.label} ${campaign.issueTitle}`} />
      <PageHeader
        title={campaign.issueTitle}
        subtitle={`${campaign.label} · ${campaign.repo}#${campaign.issueNumber} · ${campaign.featureBranch} into ${campaign.baseBranch}`}
        actions={
          <Row gap="sm" align="center">
            {can.engage ? (
              <Button variant="primary" isPending={busy === 'engage'} onPress={() => act('engage')}>
                Engage
              </Button>
            ) : null}
            {can.resume ? (
              <Button variant="primary" isPending={busy === 'resume'} onPress={() => act('resume')}>
                Resume
              </Button>
            ) : null}
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`More for ${campaign.label}`} />
              <Menu>
                <MenuItem
                  id="issue"
                  label="Open the issue"
                  icon="arrow-up-right"
                  onAction={() => open(campaign.issueUrl)}
                />
                {campaign.umbrellaPrUrl ? (
                  <MenuItem
                    id="pull"
                    label="Open the pull request"
                    icon="arrow-up-right"
                    onAction={() => open(campaign.umbrellaPrUrl ?? '')}
                  />
                ) : null}
                {campaign.reviewId ? (
                  <MenuItem
                    id="review"
                    label="Open the review"
                    icon="reviews"
                    onAction={() => router.visit(`/reviews/${campaign.reviewId}`)}
                  />
                ) : null}
                {can.sweep ? (
                  <MenuItem
                    id="sweep"
                    label="Read reviewer feedback now"
                    icon="refresh"
                    onAction={() => act('sweep')}
                  />
                ) : null}
                {can.retryFinalize ? (
                  <MenuItem
                    id="retry"
                    label="Open the pull request again"
                    icon="refresh"
                    onAction={() => act('retry-finalize')}
                  />
                ) : null}
                {can.raiseCap ? (
                  <MenuItem id="raise" label="Allow 25 more calls" icon="plus" onAction={() => act('raise25')} />
                ) : null}
                {can.hold ? <MenuItem id="hold" label="Pause" onAction={() => act('hold')} /> : null}
                {can.reengage ? (
                  <MenuItem id="reengage" label="Start again" icon="refresh" onAction={() => act('reengage')} />
                ) : null}
                {can.dismiss ? (
                  <MenuItem id="dismiss" label="Dismiss" destructive onAction={() => act('dismiss')} />
                ) : null}
                {can.abort ? <MenuItem id="abort" label="Stop" destructive onAction={() => act('abort')} /> : null}
                <MenuItem id="all" label="All campaigns" icon="missions" onAction={() => router.visit('/campaigns')} />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {campaign.lastError ? <Banner tone="critical">{campaign.lastError}</Banner> : null}
        {campaign.limitUntil ? (
          <Banner tone="info" title="Waiting for Claude">
            {`Claude's plan limit is close, so this picks up again ${formatRelative(campaign.limitUntil)}.`}
          </Banner>
        ) : null}
        {campaign.reengagedAsId ? (
          <Banner tone="info" title="Started again">
            <Button variant="plain" size="sm" onPress={() => router.visit(`/campaigns/${campaign.reengagedAsId}`)}>
              Open the new campaign
            </Button>
          </Banner>
        ) : null}

        <Stack gap="xs">
          <Row gap="sm" align="center" wrap>
            <StatusLabel tone={statusTone(campaign.status)} label={statusLabel[campaign.status]} />
            <Text variant="footnote" color={overrun(campaign) ? 'warning' : 'secondary'}>
              {spendLine(campaign)}
            </Text>
          </Row>
          {plan?.summary ? <Prose>{plan.summary}</Prose> : null}
        </Stack>

        {top ? <ChatCardView card={top} /> : null}

        <Chat campaign={campaign} chat={chat.filter((card) => card !== top)} enabled={can.chat} error={errors.body} />

        <Tasks campaign={campaign} tasks={tasks} />

        {feedback.length ? <FeedbackList feedback={feedback} /> : null}

        <Activity log={log} />
      </Stack>
    </Page>
  );
}

function ChatCardView({ card }: { card: ChatCard }) {
  const answered = answerLine(card);
  return (
    <CampaignCard
      cardId={card.id}
      title={memberLabel[card.author]}
      subtitle={formatRelative(card.createdAt)}
      body={card.body}
      options={card.options}
      recommended={card.recommended}
      isOpen={card.status === 'open'}
      footer={
        answered ? (
          <Text variant="footnote" color="secondary">
            {answered}
          </Text>
        ) : null
      }
    />
  );
}

function Chat({
  campaign,
  chat,
  enabled,
  error,
}: {
  campaign: Campaign;
  chat: ChatCard[];
  enabled: boolean;
  error?: string;
}) {
  const [text, setText] = useState('');
  const [sending, setSending] = useState(false);
  const length = text.trim().length;
  const tooLong = length > CHAT_MAX;
  const send = () =>
    router.post(
      `/campaigns/${campaign.id}/chat`,
      { body: text },
      {
        ...keep,
        onStart: () => setSending(true),
        onFinish: () => setSending(false),
        onSuccess: () => setText(''),
      },
    );

  return (
    <Section title="Team chat" count={chat.length}>
      <Stack gap="md">
        {chat.length ? (
          chat.map((card) => <ChatCardView key={card.id} card={card} />)
        ) : (
          <Text color="secondary">The PM writes here as the campaign moves, and asks you what it needs.</Text>
        )}
        {enabled ? (
          <Card>
            <Stack gap="md">
              <TextArea
                label="Message the PM"
                rows={3}
                value={text}
                onChange={setText}
                isInvalid={tooLong || !!error}
                errorMessage={tooLong ? `Keep it under ${CHAT_MAX} characters.` : error}
                placeholder="Ask how it is going, or ask for a change to the plan"
              />
              <Row justify="end">
                <Button variant="primary" isPending={sending} isDisabled={length === 0 || tooLong} onPress={send}>
                  Send
                </Button>
              </Row>
            </Stack>
          </Card>
        ) : null}
      </Stack>
    </Section>
  );
}

function Tasks({ campaign, tasks }: { campaign: Campaign; tasks: Task[] }) {
  if (!tasks.length) return null;
  return (
    <Section title="Tasks" count={tasks.length}>
      <List>
        {tasks.map((task) => (
          <ListRow
            key={task.id}
            title={`T${task.number} ${task.title}`}
            subtitle={
              <Stack gap="xs">
                <Text variant="footnote" color="secondary">
                  {taskLine(task)}
                </Text>
                {task.lastError ? <Text variant="footnote">{task.lastError}</Text> : null}
              </Stack>
            }
            trailing={
              <Row gap="sm" align="center">
                <StatusLabel tone={taskTone[task.status]} label={taskLabel[task.status]} />
                <Icon name="chevron-right" />
              </Row>
            }
            onPress={() => router.visit(`/campaigns/${campaign.id}/tasks/${task.number}`)}
          />
        ))}
      </List>
    </Section>
  );
}

function FeedbackList({ feedback }: { feedback: Feedback[] }) {
  return (
    <Section title="Reviewer feedback" count={feedback.length}>
      <List>
        {feedback.map((item) => (
          <ListRow
            key={item.id}
            title={item.author}
            subtitle={
              <Stack gap="xs">
                <Text variant="footnote" color="secondary">
                  {[`Round ${item.round}`, item.path ? `${item.path}${item.line ? `:${item.line}` : ''}` : null]
                    .filter(Boolean)
                    .join(' · ')}
                </Text>
                <Text variant="footnote">{item.body}</Text>
                {item.reply ? <Text variant="footnote" color="secondary">{`Replied: ${item.reply}`}</Text> : null}
              </Stack>
            }
            trailing={<StatusLabel tone={feedbackTone[item.status]} label={feedbackLabel[item.status]} />}
          />
        ))}
      </List>
    </Section>
  );
}

function Activity({ log }: { log: LogEvent[] }) {
  const [group, setGroup] = useState<LogGroup>('all');
  if (!log.length) return null;
  const shown = filterLog(log, group);
  return (
    <Section title="Activity" count={shown.length}>
      <Stack gap="lg">
        <Select
          label="Show"
          items={logGroups.map((id) => ({ id, label: logGroupLabel[id] }))}
          selectedKey={group}
          onSelectionChange={(key) => key !== null && setGroup(key as LogGroup)}
        />
        <Timeline
          events={shown.map((event) => ({
            id: String(event.id),
            title: event.text,
            when: `${memberLabel[event.actor]} · ${formatDateTime(event.at)}`,
            hue: event.problem ? 'red' : 'gray',
          }))}
        />
      </Stack>
    </Section>
  );
}
