import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  Form,
  FormRow,
  FormSection,
  Icon,
  List,
  ListRow,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Text,
  TextArea,
  TextField,
  Timeline,
  useShell,
} from '@anaya/ui';
import {
  agentLine,
  agentState,
  eventLabel,
  kindLabel,
  versionLine,
  type Agent,
  type PromptEvent,
  type PromptVersion,
} from '@/domain/reviews';
import { formatDateTime } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  agents: Agent[];
  selected: string | null;
  versions: PromptVersion[];
  events: PromptEvent[];
  models: string[];
  status: string | null;
  error: string | null;
  errors: Partial<Record<'model' | 'body' | 'notes', string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

export default function ReviewPrompts() {
  useLive(['reviews']);
  const { agents, selected, versions, events, models, status, error, errors } = usePage<Props>().props;
  const compact = useShell().densityComputed === 'compact';
  const agent = agents.find((candidate) => candidate.key === selected) ?? null;
  const open = (key: string) => router.visit(`/reviews/prompts/${key}`, keep);

  return (
    <Page width={compact ? 'readable' : undefined}>
      <Head title="Review prompts" />
      <PageHeader
        title="Prompts"
        subtitle="What each review agent is told, which model it runs on, and whether it runs at all."
        actions={
          <Button variant="plain" icon="reviews" onPress={() => router.visit('/reviews')}>
            Reviews
          </Button>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {compact ? (
          <Select
            label="Agent"
            items={agents.map((candidate) => ({ id: candidate.key, label: candidate.name }))}
            selectedKey={selected}
            onSelectionChange={(key) => key && open(key)}
          />
        ) : (
          <Section title="Agents" count={agents.length}>
            <List>
              {agents.map((candidate) => {
                const state = agentState(candidate);
                return (
                  <ListRow
                    key={candidate.key}
                    title={candidate.key === selected ? `${candidate.name} (open)` : candidate.name}
                    subtitle={agentLine(candidate)}
                    trailing={
                      <Row gap="sm" align="center">
                        <StatusLabel tone={state.tone} label={state.label} />
                        <Icon name="chevron-right" />
                      </Row>
                    }
                    onPress={() => open(candidate.key)}
                  />
                );
              })}
            </List>
          </Section>
        )}
        {agent ? (
          <AgentDetail
            key={agent.key}
            agent={agent}
            versions={versions}
            events={events}
            models={models}
            errors={errors}
          />
        ) : null}
      </Stack>
    </Page>
  );
}

interface DetailProps {
  agent: Agent;
  versions: PromptVersion[];
  events: PromptEvent[];
  models: string[];
  errors: Props['errors'];
}

function AgentDetail({ agent, versions, events, models, errors }: DetailProps) {
  const [writing, setWriting] = useState(false);
  const [reading, setReading] = useState<PromptVersion | null>(null);
  const active = versions.find((version) => version.active) ?? null;
  const save = (data: Record<string, string | boolean | null>) =>
    router.put(`/reviews/prompts/${agent.key}`, data, keep);
  const activate = (version: PromptVersion) =>
    router.post(`/reviews/prompts/${agent.key}/versions/${version.id}/activate`, {}, keep);
  const modelItems = [
    { id: 'default', label: `Default: ${agent.defaultModel}` },
    ...models.map((model) => ({ id: model, label: model })),
  ];

  return (
    <Stack gap="section">
      <Form aria-label={`${agent.name} settings`}>
        <FormSection title={agent.name} footer={agent.description || kindLabel[agent.kind]}>
          {agent.kind === 'specialist' ? (
            <FormRow>
              <Switch
                isSelected={agent.enabled || agent.alwaysRun}
                isDisabled={agent.alwaysRun}
                onChange={(enabled) => save({ enabled })}
              >
                {agent.alwaysRun ? 'Runs on every review' : 'Runs when triage picks it'}
              </Switch>
            </FormRow>
          ) : null}
          <FormRow>
            <Select
              label="Model"
              items={modelItems}
              selectedKey={agent.modelOverride ?? 'default'}
              errorMessage={errors.model}
              onSelectionChange={(key) => key && save({ model: key === 'default' ? null : key })}
            />
          </FormRow>
        </FormSection>
      </Form>

      <Section title="Active prompt">
        <Stack gap="sm">
          {active ? (
            <>
              <Text variant="footnote" color="secondary">{`Version ${active.version} · ${versionLine(active)}`}</Text>
              <Prose>{active.body}</Prose>
            </>
          ) : (
            <Text color="secondary">No version is active, so this agent can't run.</Text>
          )}
          <Row gap="sm">
            <Button variant="tinted" icon="plus" onPress={() => setWriting(true)}>
              New version
            </Button>
          </Row>
        </Stack>
      </Section>

      <Section title="Versions" count={versions.length}>
        <List>
          {versions.map((version) => (
            <ListRow
              key={version.id}
              title={`Version ${version.version}`}
              subtitle={versionLine(version)}
              trailing={
                <Row gap="sm" align="center">
                  {version.active ? (
                    <StatusLabel tone="success" label="Active" />
                  ) : (
                    <Button variant="plain" size="sm" onPress={() => activate(version)}>
                      Activate
                    </Button>
                  )}
                </Row>
              }
              onPress={() => setReading(version)}
            />
          ))}
        </List>
      </Section>

      {events.length ? (
        <Section title="History">
          <Timeline
            events={events.map((event) => ({
              id: String(event.id),
              title: event.detail ? `${eventLabel[event.event]}: ${event.detail}` : eventLabel[event.event],
              when: formatDateTime(event.at),
            }))}
          />
        </Section>
      ) : null}

      <VersionSheet
        key={writing ? 'open' : 'closed'}
        agent={agent}
        start={active?.body ?? ''}
        isOpen={writing}
        onClose={() => setWriting(false)}
      />
      <Sheet
        isOpen={reading !== null}
        onOpenChange={(open) => !open && setReading(null)}
        title={reading ? `Version ${reading.version}` : 'Version'}
      >
        {reading ? (
          <Stack gap="lg">
            <Text variant="footnote" color="secondary">
              {versionLine(reading)}
            </Text>
            <Prose>{reading.body}</Prose>
            {!reading.active ? (
              <Row gap="sm">
                <Button
                  variant="primary"
                  onPress={() => {
                    activate(reading);
                    setReading(null);
                  }}
                >
                  Activate this version
                </Button>
              </Row>
            ) : null}
          </Stack>
        ) : null}
      </Sheet>
    </Stack>
  );
}

function VersionSheet({
  agent,
  start,
  isOpen,
  onClose,
}: {
  agent: Agent;
  start: string;
  isOpen: boolean;
  onClose(): void;
}) {
  const form = useForm<{ body: string; notes: string; activate: boolean }>({ body: start, notes: '', activate: true });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post(`/reviews/prompts/${agent.key}/versions`, { preserveScroll: true, onSuccess: onClose });
  };
  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title={`New ${agent.name} prompt`}>
      <Form onSubmit={submit} validationErrors={form.errors} aria-label={`New ${agent.name} prompt`}>
        <Stack gap="lg">
          <TextArea
            label="Prompt"
            name="body"
            isRequired
            rows={16}
            description="Anaya adds the answer format and the pull request after it."
            value={form.data.body}
            errorMessage={form.errors.body}
            onChange={(value) => {
              form.setData('body', value);
              form.clearErrors('body');
            }}
          />
          <TextField
            label="Notes"
            name="notes"
            placeholder="What changed and why"
            value={form.data.notes}
            errorMessage={form.errors.notes}
            onChange={(value) => form.setData('notes', value)}
          />
          <Checkbox isSelected={form.data.activate} onChange={(activate) => form.setData('activate', activate)}>
            Make it the active version
          </Checkbox>
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              Save version
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}
