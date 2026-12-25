import { useState, type ReactNode } from 'react';
import { router } from '@inertiajs/react';
import { Button, Card, CardHeader, FormRow, Prose, Row, Sheet, Stack, Text, TextArea } from '@anaya/ui';
import { textNeeded, type CardOption } from '@/domain/campaigns';

export interface CampaignCardProps {
  cardId: number;
  title: ReactNode;
  subtitle?: ReactNode;
  body: string;
  options: CardOption[];
  recommended?: string | null;
  /** Shown under the body, such as how the card was answered. */
  footer?: ReactNode;
  /** Off once the card is answered or withdrawn. */
  isOpen: boolean;
  actions?: ReactNode;
}

/**
 * One card a campaign raised: a message, a question or an approval, with its options. An option
 * that asks for words opens a sheet for them. Answers post to the card, so the chat and the Inbox
 * settle the same record.
 */
export function CampaignCard({
  cardId,
  title,
  subtitle,
  body,
  options,
  recommended,
  footer,
  isOpen,
  actions,
}: CampaignCardProps) {
  const [busy, setBusy] = useState<string | null>(null);
  const [asking, setAsking] = useState<CardOption | null>(null);
  const [text, setText] = useState('');
  const [error, setError] = useState<string | undefined>();

  const answer = (option: CardOption, words?: string) => {
    setBusy(option.id);
    router.post(
      `/campaign-cards/${cardId}`,
      { option: option.id, text: words ?? null },
      {
        preserveScroll: true,
        onError: (errors) => setError(errors.text ?? errors.option),
        onSuccess: () => {
          setAsking(null);
          setText('');
        },
        onFinish: () => setBusy(null),
      },
    );
  };
  const press = (option: CardOption) => {
    if (textNeeded(option)) {
      setError(undefined);
      setAsking(option);
    } else {
      answer(option);
    }
  };
  const needed = asking ? textNeeded(asking) : 0;
  const short = text.trim().length < needed;

  return (
    <Card>
      <CardHeader title={title} subtitle={subtitle} actions={actions} level={3} />
      <Prose>{body}</Prose>
      {isOpen && options.length ? (
        <Row controls wrap>
          {options.map((option) => (
            <Button
              key={option.id}
              size="sm"
              variant={option.id === recommended ? 'primary' : 'secondary'}
              tone={option.destructive ? 'critical' : 'accent'}
              isPending={busy === option.id}
              isDisabled={busy !== null && busy !== option.id}
              onPress={() => press(option)}
            >
              {option.label}
            </Button>
          ))}
        </Row>
      ) : null}
      {error && !asking ? <Text color="critical">{error}</Text> : null}
      {footer}
      <Sheet isOpen={asking !== null} onOpenChange={(open) => !open && setAsking(null)} title={asking?.label ?? ''}>
        <Stack gap="lg">
          <TextArea
            label="Your answer"
            autoFocus
            rows={4}
            value={text}
            onChange={(value) => {
              setText(value);
              setError(undefined);
            }}
            errorMessage={error}
            description={needed > 1 ? `At least ${needed} characters.` : undefined}
          />
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setAsking(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              isDisabled={short}
              isPending={asking !== null && busy === asking.id}
              onPress={() => asking && answer(asking, text.trim())}
            >
              Send
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Card>
  );
}
