import { Button, Checkbox, Grid, Row, SearchField, SegmentedControl, Select, Stack, Switch, Symbol, Tile, useShell } from '@anaya/ui';
import {
  hasFilters,
  scopeLabel,
  scopes,
  severities,
  severityHue,
  severityLabel,
  statusLabel,
  statuses,
  toggleSeverity,
  type AlertStatus,
  type Counts,
  type Filters,
  type Scope,
} from '@/domain/security';

/** The open alerts by severity, with the exploited count first. */
export function SecurityStrip({ counts }: { counts: Counts }) {
  const compact = useShell().densityComputed === 'compact';
  return (
    <Grid min={compact ? 'sm' : 'md'}>
      <Tile
        symbol={<Symbol icon="warning" hue={counts.kev ? 'red' : 'gray'} />}
        label="Actively exploited"
        value={String(counts.kev)}
        detail="On the CISA list"
      />
      {severities.map((severity) => (
        <Tile
          key={severity}
          symbol={<Symbol icon="security" hue={counts[severity] ? severityHue[severity] : 'gray'} />}
          label={severityLabel[severity]}
          value={String(counts[severity])}
        />
      ))}
    </Grid>
  );
}

interface FilterBarProps {
  filters: Filters;
  onChange(change: Partial<Filters>): void;
  /** Shows the repository search, on the board only. */
  search?: boolean;
}

/** State, severity, scope and exploited filters. A select replaces the segmented control on phones. */
export function SecurityFilterBar({ filters, onChange, search }: FilterBarProps) {
  const compact = useShell().densityComputed === 'compact';
  const stateItems = statuses.map((id) => ({ id, label: statusLabel[id] }));
  const scopeItems = [{ id: 'any', label: 'Any scope' }, ...scopes.map((id) => ({ id, label: scopeLabel[id] }))];
  const pickState = (key: string | number | null) => key !== null && onChange({ state: key as AlertStatus });
  return (
    <Stack gap="md">
      {compact ? (
        <Select label="Show" items={stateItems} selectedKey={filters.state} onSelectionChange={pickState} />
      ) : (
        <SegmentedControl label="Show alerts" items={stateItems} selectedKey={filters.state} onSelectionChange={pickState} />
      )}
      {search ? (
        <SearchField
          variant="inline"
          aria-label="Search repositories"
          placeholder="Search owner, name or owner/name"
          value={filters.q}
          onChange={(q) => onChange({ q })}
          onClear={() => onChange({ q: '' })}
        />
      ) : null}
      <Row gap="md" wrap align="center">
        {severities.map((severity) => (
          <Checkbox
            key={severity}
            isSelected={filters.severities.includes(severity)}
            onChange={(on) => onChange({ severities: toggleSeverity(filters.severities, severity, on) })}
          >
            {severityLabel[severity]}
          </Checkbox>
        ))}
      </Row>
      <Row gap="md" wrap align="center">
        <Select
          label="Scope"
          items={scopeItems}
          selectedKey={filters.scope ?? 'any'}
          onSelectionChange={(key) => key !== null && onChange({ scope: key === 'any' ? null : (key as Scope) })}
        />
        <Switch isSelected={filters.kev} onChange={(kev) => onChange({ kev })}>
          Exploited only
        </Switch>
        {hasFilters(filters) ? (
          <Button
            variant="plain"
            onPress={() => onChange({ state: 'open', severities: [], scope: null, kev: false, q: '' })}
          >
            Reset filters
          </Button>
        ) : null}
      </Row>
    </Stack>
  );
}
