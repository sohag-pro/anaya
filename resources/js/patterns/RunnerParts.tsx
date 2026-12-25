import { useState } from 'react';
import { Button, FormRow, ListRow, Menu, MenuItem, MenuTrigger, Sheet, Stack, StatusLabel, Text } from '@anaya/ui';
import {
  actionLabel,
  actionsFor,
  armLabel,
  durationText,
  outcomeLabel,
  outcomeTone,
  purposeLabel,
  recipeLine,
  type EnvAction,
  type Environment,
  type Run,
} from '@/domain/runner';
import { formatRelative } from '@/lib/format';

export interface EnvironmentActionsProps {
  env: Environment;
  onAction(action: EnvAction): void;
}

/** The actions menu for one runner environment. Destroy asks first. */
export function EnvironmentActions({ env, onAction }: EnvironmentActionsProps) {
  const [destroying, setDestroying] = useState(false);
  const actions = actionsFor(env.state);
  if (!actions.length) return null;
  return (
    <>
      <MenuTrigger>
        <Button variant="plain" size="sm" icon="ellipsis" label={`Actions for ${env.project}`} />
        <Menu>
          {actions.map((action) => (
            <MenuItem
              key={action}
              id={action}
              label={action === 'arm' ? armLabel(env.state) : actionLabel[action]}
              destructive={action === 'destroy'}
              onAction={() => (action === 'destroy' ? setDestroying(true) : onAction(action))}
            />
          ))}
        </Menu>
      </MenuTrigger>
      <Sheet isOpen={destroying} onOpenChange={setDestroying} title={`Destroy ${env.project}?`}>
        <Stack gap="lg">
          <Text>Its containers, volumes and workspace on the runner go. The next build starts from scratch.</Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setDestroying(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              tone="critical"
              onPress={() => {
                setDestroying(false);
                onAction('destroy');
              }}
            >
              Destroy
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </>
  );
}

/** The recipe, last use and repairs of an environment, in one line. */
export function environmentSubtitle(env: Environment): string {
  return [
    recipeLine(env),
    env.lastExecAt ? `Last used ${formatRelative(env.lastExecAt)}` : null,
    env.repairAttempts ? `${env.repairAttempts} repair${env.repairAttempts === 1 ? '' : 's'}` : null,
  ]
    .filter(Boolean)
    .join(' · ');
}

/** One command run on the runner. */
export function RunRow({ run, showRepository }: { run: Run; showRepository?: boolean }) {
  const subtitle = [
    showRepository && run.repository ? run.repository : null,
    purposeLabel(run.purpose),
    durationText(run.durationMs),
    formatRelative(run.startedAt),
  ]
    .filter(Boolean)
    .join(' · ');
  return (
    <ListRow
      leading={<StatusLabel tone={outcomeTone[run.outcome]} label={outcomeLabel[run.outcome]} />}
      title={run.command}
      subtitle={run.error ?? subtitle}
    />
  );
}
