import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage, usePoll } from '@inertiajs/react';
import { parseAbsolute, type ZonedDateTime } from '@internationalized/date';
import {
  Banner,
  Button,
  CheckCircle,
  DateTimeField,
  Dot,
  Form,
  FormRow,
  FormSection,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Row,
  Section,
  SegmentedControl,
  Select,
  Sheet,
  Stack,
  Text,
  TextArea,
  TextField,
  useShell,
} from '@anaya/ui';
import {
  bucketTitles,
  duePresets,
  groupActive,
  presetDue,
  priorities,
  priorityLabel,
  priorityTone,
  statusLabel,
  type DuePreset,
  type Priority,
  type Task,
} from '@/domain/tasks';
import { countdown, splitUpcoming, urgencyTone, type Deadline, type Deadlines } from '@/domain/deadlines';
import { formatDay, formatDue, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { takeCreate } from '@/lib/url';

type View = 'inbox' | 'active' | 'deadlines' | 'done';

interface Props {
  view: View;
  tasks: Task[];
  counts: { inbox: number; active: number; overdue: number };
  timezone: string;
  deadlines: Deadlines | null;
  status: string | null;
  error: string | null;
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function TasksIndex() {
  useLive(['tasks']);
  const { view, tasks, counts, timezone, deadlines, status, error } = usePage<Props>().props;
  const [finding, setFinding] = useState(false);
  const [answering, setAnswering] = useState<Task | null>(null);
  // Proposals from a background reading land in the inbox; keep it fresh while it is open.
  usePoll(10_000, { only: ['tasks', 'counts'] }, { autoStart: view === 'inbox' });
  const compact = useShell().densityComputed === 'compact';
  // A notification opens the task it is about: /tasks?task=12.
  const [editing, setEditing] = useState<Task | 'new' | null>(() => {
    if (takeCreate()) return 'new';
    const id = Number(new URLSearchParams(window.location.search).get('task'));
    return (id && tasks.find((candidate) => candidate.id === id)) || null;
  });
  // The sheet keeps its task while it closes, so the content stays put during the animation.
  const [sheetOpen, setSheetOpen] = useState(editing !== null);
  const edit = (task: Task | 'new') => {
    setEditing(task);
    setSheetOpen(true);
  };

  const views = [
    { id: 'inbox', label: counts.inbox > 0 ? `Inbox (${counts.inbox})` : 'Inbox' },
    { id: 'active', label: 'Active' },
    { id: 'deadlines', label: 'Deadlines' },
  ];

  const subtitle = counts.overdue > 0 ? `${counts.active} open · ${counts.overdue} overdue` : `${counts.active} open`;

  return (
    <Page width="readable">
      <Head title="Tasks" />
      <PageHeader
        title="Tasks"
        subtitle={subtitle}
        actions={
          compact ? undefined : (
            <Row gap="sm" align="center">
              <Button variant="tinted" onPress={() => setFinding(true)}>
                Find in text
              </Button>
              <Button variant="primary" icon="plus" onPress={() => edit('new')}>
                New task
              </Button>
            </Row>
          )
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Row gap="sm" align="center" justify="between">
          <SegmentedControl
            label="Show"
            items={views}
            // Done sits behind Show done at the end of Active, so no segment is selected there.
            selectedKey={view === 'done' ? undefined : view}
            onSelectionChange={(key) => router.get('/tasks', key === 'active' ? {} : { view: key }, keep)}
          />
          {/* On a phone the toolbar's search floats where the header action would sit. */}
          {compact ? (
            <Row gap="xs" align="center">
              <Button variant="tinted" onPress={() => setFinding(true)}>
                Find
              </Button>
              <Button variant="primary" icon="plus" label="New task" onPress={() => edit('new')} />
            </Row>
          ) : null}
        </Row>
        {view === 'active' ? (
          <>
            <ActiveList tasks={tasks} timezone={timezone} onEdit={edit} />
            <Row>
              <Button variant="plain" onPress={() => router.get('/tasks', { view: 'done' }, keep)}>
                Show done
              </Button>
            </Row>
          </>
        ) : view === 'inbox' ? (
          <InboxList tasks={tasks} timezone={timezone} onEdit={edit} onAnswer={setAnswering} />
        ) : view === 'deadlines' ? (
          <DeadlineList deadlines={deadlines} timezone={timezone} />
        ) : (
          <DoneList tasks={tasks} />
        )}
      </Stack>
      <Sheet isOpen={finding} onOpenChange={setFinding} title="Find tasks in text">
        {finding ? <FindForm onDone={() => setFinding(false)} /> : null}
      </Sheet>
      <Sheet
        isOpen={answering !== null}
        onOpenChange={(open) => !open && setAnswering(null)}
        title="Answer the question"
      >
        {answering ? <AnswerForm task={answering} onDone={() => setAnswering(null)} /> : null}
      </Sheet>
      {editing !== null ? (
        <TaskSheet
          key={editing === 'new' ? 'new' : editing.id}
          task={editing === 'new' ? null : editing}
          isOpen={sheetOpen}
          timezone={timezone}
          onClose={() => setSheetOpen(false)}
        />
      ) : null}
    </Page>
  );
}

/** The current time, refreshed every 30 seconds so countdowns stay true while the page is open. */
function useNow(): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}

function deadlineDue(deadline: Deadline, timezone: string, now: Date): string {
  const due = deadline.allDay
    ? `${formatDay(deadline.dueAt, timezone, now)}, end of day`
    : formatDue(deadline.dueAt, timezone, now);
  return deadline.course ? `${deadline.course} · Due ${due}` : `Due ${due}`;
}

function DeadlineRow({ deadline, timezone, now }: { deadline: Deadline; timezone: string; now: Date }) {
  const choose = (choice: 'track' | 'ignore') => router.post(`/deadlines/${deadline.id}/${choice}`, {}, keep);
  const upcoming = new Date(deadline.dueAt) > now;
  return (
    <ListRow
      title={deadline.summary}
      subtitle={
        <Row gap="xs" align="center">
          {deadline.tracked && upcoming ? <Dot tone={urgencyTone(deadline.dueAt, now)} /> : null}
          <span>{deadlineDue(deadline, timezone, now)}</span>
        </Row>
      }
      trailing={
        upcoming ? (
          <Row gap="xs" align="center">
            <Text variant="subheadline" color={deadline.tracked ? 'primary' : 'secondary'} numeric>
              {countdown(deadline.dueAt, now)}
            </Text>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`Actions for ${deadline.summary}`} />
              <Menu>
                {deadline.tracked ? (
                  <MenuItem id="ignore" label="Ignore, no reminders" onAction={() => choose('ignore')} />
                ) : (
                  <MenuItem id="track" label="Track with reminders" onAction={() => choose('track')} />
                )}
              </Menu>
            </MenuTrigger>
          </Row>
        ) : undefined
      }
    />
  );
}

function DeadlineList({ deadlines, timezone }: { deadlines: Deadlines | null; timezone: string }) {
  const now = useNow();
  if (!deadlines || deadlines.feeds === 0) {
    return (
      <Stack gap="md">
        <Empty>Subscribe to a course or school calendar and its deadlines count down here.</Empty>
        <Row>
          <Button variant="tinted" onPress={() => router.visit('/settings/deadlines')}>
            Add a calendar feed
          </Button>
        </Row>
      </Stack>
    );
  }
  const { tracked, untracked } = splitUpcoming(deadlines.upcoming);
  if (tracked.length === 0 && untracked.length === 0 && deadlines.past.length === 0) {
    return <Empty>Nothing coming up in your calendar feeds.</Empty>;
  }
  const section = (title: string, items: Deadline[]) =>
    items.length > 0 ? (
      <Section title={title} count={items.length}>
        <List>
          {items.map((deadline) => (
            <DeadlineRow key={deadline.id} deadline={deadline} timezone={timezone} now={now} />
          ))}
        </List>
      </Section>
    ) : null;
  return (
    <>
      {tracked.length === 0 ? <Empty>No tracked deadlines coming up.</Empty> : section('Coming up', tracked)}
      {section('Not tracked', untracked)}
      {section('Passed', deadlines.past)}
    </>
  );
}

function Empty({ children }: { children: string }) {
  return (
    <Text as="p" color="secondary">
      {children}
    </Text>
  );
}

function dueLine(task: Task, timezone: string): string | null {
  const parts: string[] = [];
  if (task.dueAt) parts.push(formatDue(task.dueAt, timezone));
  if (task.status === 'doing' || task.status === 'snoozed') parts.push(statusLabel[task.status]);
  const firstLine = task.notes?.split('\n').find((line) => line.trim());
  if (firstLine) parts.push(firstLine.trim());
  return parts.length > 0 ? parts.join(' · ') : null;
}

/** The priority, when it stands out, then the due line. */
function TaskSubtitle({ task, line }: { task: Task; line: string | null }) {
  const tone = priorityTone(task.priority);
  if (!tone) return line;
  return (
    <Row gap="xs" align="center">
      <Dot tone={tone} />
      <span>{line ? `${priorityLabel(task.priority)} · ${line}` : priorityLabel(task.priority)}</span>
    </Row>
  );
}

const act = (task: Task, action: string) => router.post(`/tasks/${task.id}/${action}`, {}, keep);
const snooze = (task: Task, preset: string) => router.post(`/tasks/${task.id}/snooze/${preset}`, {}, keep);
const remove = (task: Task) => router.delete(`/tasks/${task.id}`, keep);

function ActiveList({ tasks, timezone, onEdit }: { tasks: Task[]; timezone: string; onEdit(task: Task): void }) {
  // The clock when the list rendered from the server; each visit or reload brings a fresh one.
  const [now] = useState(() => new Date());
  const groups = useMemo(() => groupActive(tasks, now, timezone), [tasks, now, timezone]);
  if (groups.length === 0) return <Empty>Nothing to do. Add a task with New task.</Empty>;

  return (
    <>
      {groups.map(({ bucket, tasks: members }) => (
        <Section key={bucket} title={bucketTitles[bucket]} count={members.length}>
          <List>
            {members.map((task) => (
              <ListRow
                key={task.id}
                leading={
                  <CheckCircle checked={false} label={`Mark ${task.title} done`} onChange={() => act(task, 'done')} />
                }
                title={task.title}
                subtitle={<TaskSubtitle task={task} line={dueLine(task, timezone)} />}
                trailing={
                  <MenuTrigger>
                    <Button variant="plain" icon="ellipsis" label={`Actions for ${task.title}`} />
                    <Menu>
                      {task.status !== 'doing' ? (
                        <MenuItem id="start" label="Start" onAction={() => act(task, 'start')} />
                      ) : null}
                      <MenuItem id="1h" label="Snooze 1 hour" onAction={() => snooze(task, '1h')} />
                      <MenuItem id="3h" label="Snooze 3 hours" onAction={() => snooze(task, '3h')} />
                      <MenuItem id="tomorrow" label="Tomorrow at 9:00" onAction={() => snooze(task, 'tomorrow')} />
                      <MenuItem id="next_week" label="Next Monday at 9:00" onAction={() => snooze(task, 'next_week')} />
                      <MenuItem id="edit" label="Edit" onAction={() => onEdit(task)} />
                      <MenuItem id="discard" label="Discard" onAction={() => act(task, 'discard')} />
                      <MenuItem id="delete" label="Delete" destructive onAction={() => remove(task)} />
                    </Menu>
                  </MenuTrigger>
                }
              />
            ))}
          </List>
        </Section>
      ))}
    </>
  );
}

function InboxList({
  tasks,
  timezone,
  onEdit,
  onAnswer,
}: {
  tasks: Task[];
  timezone: string;
  onEdit(task: Task): void;
  onAnswer(task: Task): void;
}) {
  if (tasks.length === 0)
    return <Empty>Nothing waiting. Tasks found in your notes and messages land here first.</Empty>;

  return (
    <List>
      {tasks.map((task) => (
        <ListRow
          key={task.id}
          title={task.title}
          subtitle={
            <TaskSubtitle
              task={task}
              line={
                task.status === 'needs_clarification'
                  ? (task.question ?? statusLabel[task.status])
                  : dueLine(task, timezone)
              }
            />
          }
          trailing={
            <Row gap="xs" align="center">
              {task.status === 'needs_clarification' ? (
                <Button variant="tinted" size="sm" onPress={() => onAnswer(task)}>
                  Answer
                </Button>
              ) : null}
              {task.status === 'proposed' ? (
                <Button variant="tinted" size="sm" onPress={() => act(task, 'approve')}>
                  Add
                </Button>
              ) : null}
              <MenuTrigger>
                <Button variant="plain" icon="ellipsis" label={`Actions for ${task.title}`} />
                <Menu>
                  <MenuItem id="edit" label="Edit" onAction={() => onEdit(task)} />
                  <MenuItem id="discard" label="Discard" onAction={() => act(task, 'discard')} />
                </Menu>
              </MenuTrigger>
            </Row>
          }
        />
      ))}
    </List>
  );
}

/** "just now", "2 hours ago". */
const doneWhen = (iso: string) => {
  const relative = formatRelative(iso);
  return relative === 'now' ? 'just now' : relative;
};

function DoneList({ tasks }: { tasks: Task[] }) {
  if (tasks.length === 0) return <Empty>Nothing done yet.</Empty>;

  return (
    <Section title="Done" count={tasks.length}>
      <List>
        {tasks.map((task) => (
          <ListRow
            key={task.id}
            leading={
              <CheckCircle
                checked={task.status === 'done'}
                label={`Reopen ${task.title}`}
                onChange={() => act(task, 'reopen')}
              />
            }
            title={task.title}
            subtitle={
              task.status === 'done' && task.completedAt
                ? `Done ${doneWhen(task.completedAt)}`
                : statusLabel[task.status]
            }
            trailing={
              <MenuTrigger>
                <Button variant="plain" icon="ellipsis" label={`Actions for ${task.title}`} />
                <Menu>
                  <MenuItem id="reopen" label="Reopen" onAction={() => act(task, 'reopen')} />
                  <MenuItem id="delete" label="Delete" destructive onAction={() => remove(task)} />
                </Menu>
              </MenuTrigger>
            }
          />
        ))}
      </List>
    </Section>
  );
}

interface FormData {
  title: string;
  notes: string;
  priority: Priority;
  due: DuePreset | 'custom';
}

const customDue = { id: 'custom', label: 'Pick a date and time' };

function TaskSheet({
  task,
  isOpen,
  timezone,
  onClose,
}: {
  task: Task | null;
  isOpen: boolean;
  timezone: string;
  onClose(): void;
}) {
  const form = useForm<FormData>({
    title: task?.title ?? '',
    notes: task?.notes ?? '',
    priority: task?.priority ?? 'p2',
    due: task?.dueAt ? 'custom' : 'none',
  });
  // The picked moment, kept in the owner's timezone while it is edited.
  const [picked, setPicked] = useState<ZonedDateTime | null>(() =>
    task?.dueAt ? parseAbsolute(task.dueAt, timezone).set({ second: 0, millisecond: 0 }) : null,
  );
  const [pickError, setPickError] = useState<string | undefined>();

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (form.data.due === 'custom' && !picked) {
      setPickError('Pick a date and time, or choose No due date.');
      return;
    }
    form.transform((data) => ({
      title: data.title,
      notes: data.notes,
      priority: data.priority,
      due_at: data.due === 'custom' ? picked?.toDate().toISOString() : presetDue(data.due, timezone),
    }));
    const options = { ...keep, onSuccess: onClose };
    if (task) form.put(`/tasks/${task.id}`, options);
    else form.post('/tasks', options);
  };

  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title={task ? 'Edit task' : 'New task'}>
      <Form onSubmit={submit} validationErrors={form.errors} aria-label={task ? 'Edit task' : 'New task'}>
        <Stack gap="lg">
          <FormSection>
            <FormRow>
              <TextField
                label="Title"
                name="title"
                isRequired
                autoFocus={!task}
                value={form.data.title}
                errorMessage={form.errors.title}
                onChange={(value) => {
                  form.setData('title', value);
                  form.clearErrors('title');
                }}
              />
            </FormRow>
            <FormRow>
              <Select
                label="Due"
                name="due"
                items={[...duePresets, customDue]}
                selectedKey={form.data.due}
                errorMessage={(form.errors as Partial<Record<string, string>>).due_at}
                onSelectionChange={(key) => {
                  if (!key) return;
                  form.setData('due', key as FormData['due']);
                  // Start the picker from tomorrow at 9:00 when nothing is picked yet.
                  if (key === 'custom' && !picked) {
                    setPicked(parseAbsolute(presetDue('tomorrow', timezone)!, timezone));
                  }
                }}
              />
            </FormRow>
            {form.data.due === 'custom' ? (
              <FormRow>
                <DateTimeField
                  label="Due date and time"
                  value={picked}
                  errorMessage={pickError}
                  hideTimeZone
                  onChange={(value) => {
                    setPicked(value);
                    setPickError(undefined);
                  }}
                />
              </FormRow>
            ) : null}
            <FormRow>
              <Select
                label="Priority"
                name="priority"
                items={priorities}
                selectedKey={form.data.priority}
                onSelectionChange={(key) => key && form.setData('priority', key as Priority)}
              />
            </FormRow>
            <FormRow>
              <TextArea
                label="Notes"
                name="notes"
                value={form.data.notes}
                errorMessage={form.errors.notes}
                onChange={(value) => {
                  form.setData('notes', value);
                  form.clearErrors('notes');
                }}
              />
            </FormRow>
          </FormSection>
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              {task ? 'Save' : 'Add task'}
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}

function FindForm({ onDone }: { onDone(): void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  return (
    <Form
      aria-label="Find tasks in text"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        router.post('/tasks/extract', { text }, { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) });
      }}
    >
      <Stack gap="lg">
        <TextArea
          label="Text"
          name="text"
          value={text}
          onChange={setText}
          maxLength={80_000}
          description="A meeting transcript, an email or a list of things to remember. Tasks found here wait in the inbox for you to add."
        />
        <Row gap="sm">
          <Button type="submit" variant="primary" isDisabled={busy || text.trim() === ''}>
            Find tasks
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
        </Row>
      </Stack>
    </Form>
  );
}

function AnswerForm({ task, onDone }: { task: Task; onDone(): void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [answer, setAnswer] = useState('');
  const [busy, setBusy] = useState(false);
  return (
    <Form
      aria-label="Answer the question"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        router.post(
          `/tasks/${task.id}/clarify`,
          { answer },
          { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) },
        );
      }}
    >
      <Stack gap="lg">
        <Text>{task.question ?? 'What should these tasks be?'}</Text>
        <TextField label="Your answer" name="answer" value={answer} onChange={setAnswer} maxLength={2000} isRequired />
        <Row gap="sm">
          <Button type="submit" variant="primary" isDisabled={busy || answer.trim() === ''}>
            Send
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
        </Row>
      </Stack>
    </Form>
  );
}
