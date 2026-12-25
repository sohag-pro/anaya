import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  Form,
  FormRow,
  Icon,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  SegmentedControl,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Symbol,
  Text,
  TextField,
  useShell,
} from '@anaya/ui';
import {
  countReviews,
  filterLabel,
  filterReviews,
  resultLine,
  reviewLine,
  statusLabel,
  statusTone,
  type Pulls,
  type ReviewFilter,
  type ReviewRow,
} from '@/domain/reviews';
import { startLine } from '@/domain/watcher';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface RepoChoice {
  id: number;
  fullName: string;
}

interface Props {
  reviews: ReviewRow[];
  repositories: RepoChoice[];
  gate: boolean;
  watching: number | null;
  pulls?: Pulls;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const filters: ReviewFilter[] = ['all', 'needs_you', 'running', 'done'];

export default function ReviewsIndex() {
  useLive(['reviews']);
  const { reviews, repositories, gate, watching, pulls, status, error } = usePage<Props>().props;
  const compact = useShell().densityComputed === 'compact';
  const [filter, setFilter] = useState<ReviewFilter>('all');
  const [search, setSearch] = useState('');
  const [starting, setStarting] = useState(false);
  const counts = countReviews(reviews);
  const shown = filterReviews(reviews, filter, search);
  const choices = filters.map((id) => ({ id, label: `${filterLabel[id]} ${counts[id]}` }));
  const pick = (key: string | number | null) => key !== null && setFilter(key as ReviewFilter);

  return (
    <Page>
      <Head title="Reviews" />
      <PageHeader
        title="Reviews"
        subtitle="Claude's specialists read a pull request, and you decide what gets posted."
        actions={
          <Row gap="sm" align="center">
            <Button variant="plain" icon="assistant" onPress={() => router.visit('/reviews/prompts')}>
              Prompts
            </Button>
            <Button variant="tinted" icon="plus" onPress={() => setStarting(true)}>
              New review
            </Button>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Section title={filterLabel[filter]} count={shown.length}>
          <Stack gap="lg">
            {compact ? (
              <Select label="Show" items={choices} selectedKey={filter} onSelectionChange={pick} />
            ) : (
              <SegmentedControl label="Filter reviews" items={choices} selectedKey={filter} onSelectionChange={pick} />
            )}
            <SearchField
              variant="inline"
              aria-label="Search reviews"
              placeholder="Search reviews"
              value={search}
              onChange={setSearch}
              onClear={() => setSearch('')}
            />
            {shown.length ? (
              <List>
                {shown.map((review) => {
                  const result = resultLine(review);
                  return (
                    <ListRow
                      key={review.id}
                      leading={
                        <Symbol icon="reviews" hue={statusTone(review.status) === 'neutral' ? 'gray' : 'orange'} />
                      }
                      title={review.title || `${review.repo}#${review.number}`}
                      subtitle={
                        <Stack gap="xs">
                          <Text variant="footnote" color="secondary">
                            {reviewLine(review)}
                          </Text>
                          {result ? <Text variant="footnote">{result}</Text> : null}
                        </Stack>
                      }
                      trailing={
                        <Row gap="sm" align="center">
                          <StatusLabel tone={statusTone(review.status)} label={statusLabel[review.status]} />
                          <Icon name="chevron-right" />
                        </Row>
                      }
                      onPress={() => router.visit(`/reviews/${review.id}`)}
                    />
                  );
                })}
              </List>
            ) : (
              <Text color="secondary">
                {reviews.length ? 'No review matches.' : 'No reviews yet. Start one from a pull request link.'}
              </Text>
            )}
            <Text variant="footnote" color="secondary">
              {startLine(gate, watching)}
            </Text>
          </Stack>
        </Section>
      </Stack>
      <StartSheet
        key={starting ? 'open' : 'closed'}
        isOpen={starting}
        repositories={repositories}
        pulls={pulls}
        gate={gate}
        onClose={() => setStarting(false)}
      />
    </Page>
  );
}

interface StartSheetProps {
  isOpen: boolean;
  repositories: RepoChoice[];
  pulls?: Pulls;
  gate: boolean;
  onClose(): void;
}

function StartSheet({ isOpen, repositories, pulls, gate, onClose }: StartSheetProps) {
  const form = useForm<{ url: string; approve: boolean }>({ url: '', approve: true });
  const [repo, setRepo] = useState<string | null>(pulls?.repo ? String(pulls.repo) : null);
  const [loading, setLoading] = useState(false);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/reviews', { preserveScroll: true, onSuccess: onClose });
  };
  const choose = (key: string | null) => {
    setRepo(key);
    if (!key) return;
    setLoading(true);
    router.reload({ only: ['pulls'], data: { repo: key }, onFinish: () => setLoading(false) });
  };
  const items = pulls && repo && String(pulls.repo) === repo ? pulls.items : [];
  const pullChoices = items.map((pull) => ({
    id: pull.url,
    label: `#${pull.number} ${pull.title}${pull.draft ? ' (draft)' : ''}`,
  }));
  const picked = items.find((pull) => pull.url === form.data.url);

  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title="New review">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="New review">
        <Stack gap="lg">
          <TextField
            label="Pull request"
            name="url"
            isRequired
            autoFocus
            placeholder="https://github.com/example-org/example-app/pull/12"
            description="Paste its GitHub link, or pick it from a repository below."
            value={form.data.url}
            errorMessage={form.errors.url}
            onChange={(value) => {
              form.setData('url', value);
              form.clearErrors('url');
            }}
          />
          {repositories.length ? (
            <Select
              label="Repository"
              placeholder="Choose a repository"
              items={repositories.map((choice) => ({ id: String(choice.id), label: choice.fullName }))}
              selectedKey={repo}
              onSelectionChange={choose}
            />
          ) : null}
          {repo && loading ? <Text color="secondary">Asking GitHub for open pull requests…</Text> : null}
          {repo && !loading && pulls?.error ? <Banner tone="warning">{pulls.error}</Banner> : null}
          {repo && !loading && !pulls?.error && pulls && String(pulls.repo) === repo ? (
            pullChoices.length ? (
              <Select
                label="Open pull request"
                placeholder="Choose a pull request"
                items={pullChoices}
                selectedKey={picked ? picked.url : null}
                onSelectionChange={(key) => key && form.setData('url', key)}
                description={
                  picked
                    ? `${picked.author ?? 'Unknown author'} · updated ${formatRelative(picked.updatedAt)}`
                    : undefined
                }
              />
            ) : (
              <Text color="secondary">This repository has no open pull requests.</Text>
            )
          ) : null}
          {gate ? (
            <Checkbox isSelected={form.data.approve} onChange={(approve) => form.setData('approve', approve)}>
              Start reviewing now. Leave it off to look first and approve from the review.
            </Checkbox>
          ) : null}
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              {form.processing ? 'Reading the pull request…' : 'Start review'}
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}
