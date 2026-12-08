import { Card, Grid, Stack, Text } from '@anaya/ui';
import { combinations, comboKey, type GalleryEntry } from '@anaya/ui/gallery';
import { useLayoutEffect, useRef, useState } from 'react';

function Cell({ combo, entry }: { combo: Record<string, string>; entry: GalleryEntry }) {
  const key = comboKey(combo);
  const preview = useRef<HTMLDivElement>(null);
  const [html, setHtml] = useState('');
  useLayoutEffect(() => {
    setHtml(preview.current?.innerHTML ?? '');
  }, [entry, key]);
  return (
    <div data-gallery-combo={key}>
      <Stack gap="xs">
        <div ref={preview} data-gallery-render>{entry.render(combo)}</div>
        <Text variant="caption" color="secondary">
          {key || 'default'}
        </Text>
        <details>
          <summary>HTML</summary>
          <pre>
            <code>{html}</code>
          </pre>
        </details>
      </Stack>
    </div>
  );
}

/** One entry on its own: every combination, then the extras. It needs no App around it. */
export function ComponentPage({ entry }: { entry: GalleryEntry }) {
  const cells = (
    <Grid min="lg">
      {combinations(entry.options).map((combo) => (
        <Cell key={comboKey(combo)} combo={combo} entry={entry} />
      ))}
    </Grid>
  );
  return (
    <Stack gap="lg">
      <Text variant="title-2" as="h2">
        {entry.name}
      </Text>
      {entry.onBackdrop ? cells : <Card>{cells}</Card>}
      {entry.extras?.map((extra) => (
        <Stack key={extra.label} gap="sm">
          <Text variant="title-3" as="h3">
            {extra.label}
          </Text>
          <div data-gallery-render>{extra.render()}</div>
        </Stack>
      ))}
    </Stack>
  );
}
