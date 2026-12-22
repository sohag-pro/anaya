import { accents, applySettings, Button, Card, Page, Row, Stack, Text, textSizes, type UiSettings } from '@anaya/ui';
import { useEffect, useState } from 'react';
import { ComponentPage } from './ComponentPage';
import { entries } from './entries';
import { ScreenPage } from './ScreenPage';
import { screens } from './screens';
import { readState, writeState, type GalleryState } from './url';

function capitalize(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1);
}

interface ChoiceProps<T extends string> {
  label: string;
  values: readonly T[];
  current: T;
  onChoose(value: T): void;
}

function Choice<T extends string>({ label, values, current, onChoose }: ChoiceProps<T>) {
  return (
    <div role="group" aria-label={label}>
      <Row gap="xs" wrap>
        {values.map((value) => (
          <Button
            key={value}
            size="sm"
            variant={value === current ? 'tinted' : 'plain'}
            aria-pressed={value === current}
            onPress={() => onChoose(value)}
          >
            {capitalize(value)}
          </Button>
        ))}
      </Row>
    </div>
  );
}

function Toggle({ label, on, onToggle }: { label: string; on: boolean; onToggle(): void }) {
  return (
    <Button size="sm" variant={on ? 'tinted' : 'plain'} aria-pressed={on} onPress={onToggle}>
      {label}
    </Button>
  );
}

export function App() {
  const [state, setState] = useState<GalleryState>(() => readState(location.search));
  const change = (patch: Partial<GalleryState>) => setState((previous) => ({ ...previous, ...patch }));

  useEffect(() => {
    applySettings(state);
    history.replaceState(null, '', `${location.pathname}${writeState(state)}`);
  }, [state]);

  const screen = screens.find((candidate) => candidate.name === state.screen);
  const entry = entries.find((candidate) => candidate.name === state.component) ?? entries[0];
  const activeName = (screen ?? entry)?.name;
  useEffect(() => {
    document.title = activeName ? `${activeName} · Anaya` : 'Gallery · Anaya';
  }, [activeName]);

  // The phone frame: the screen is the whole document, with no gallery around it.
  if (screen && state.viewport === 'compact') return screen.render('compact');

  const componentPage = entry ? <ComponentPage entry={entry} /> : null;
  const page = screen ? <ScreenPage entry={screen} settings={state} /> : componentPage;
  if (state.embed) return <Page>{page}</Page>;

  const setting = <K extends keyof UiSettings>(key: K) => (value: UiSettings[K]) => change({ [key]: value });
  // The compact preview is this same page in an iframe, so its viewport is the phone's.
  // The query is relative, so the frame loads whichever page is running the gallery. It names frame=regular although that is the default.
  const frameQuery = new URLSearchParams(writeState({ ...state, frame: 'regular', embed: true }));
  frameQuery.set('frame', 'regular');
  const frameSource = `?${frameQuery}`;

  return (
    <Page>
      <Stack gap="lg">
        <Text variant="large-title" as="h1">
          Gallery
        </Text>
        {/* The chosen settings show as tinted buttons, and tinted buttons sit on glass, so the controls sit on a card. */}
        <Card>
          <Row gap="lg" wrap>
            <Choice label="Appearance" values={['system', 'light', 'dark']} current={state.appearance} onChoose={setting('appearance')} />
            <Choice label="Accent" values={accents} current={state.accent} onChoose={setting('accent')} />
            <Choice label="Text size" values={textSizes} current={state.textSize} onChoose={setting('textSize')} />
          </Row>
          <Row gap="lg" wrap>
            <Row gap="xs" wrap>
              <Toggle label="Reduce transparency" on={state.reduceTransparency} onToggle={() => change({ reduceTransparency: !state.reduceTransparency })} />
              <Toggle label="Increase contrast" on={state.increaseContrast} onToggle={() => change({ increaseContrast: !state.increaseContrast })} />
              <Toggle label="Reduce motion" on={state.reduceMotion} onToggle={() => change({ reduceMotion: !state.reduceMotion })} />
            </Row>
            {/* A screen shows both viewports itself. */}
            {!screen && <Choice label="Size" values={['regular', 'compact'] as const} current={state.frame} onChoose={(frame) => change({ frame })} />}
          </Row>
          <nav aria-label="Components">
            <Row gap="xs" wrap>
              {entries.map((candidate) => (
                <Toggle
                  key={candidate.name}
                  label={candidate.name}
                  on={!screen && candidate.name === state.component}
                  onToggle={() => change({ component: candidate.name, screen: '' })}
                />
              ))}
            </Row>
          </nav>
          {screens.length > 0 && (
            <nav aria-label="Screens">
              <Row gap="xs" wrap>
                {screens.map((candidate) => (
                  <Toggle
                    key={candidate.name}
                    label={candidate.name}
                    on={candidate === screen}
                    onToggle={() => change({ screen: candidate.name })}
                  />
                ))}
              </Row>
            </nav>
          )}
        </Card>
        {/* A screen shows both viewports itself. */}
        {!screen && state.frame === 'compact' ? <iframe title="Compact preview" src={frameSource} width={390} height={844} frameBorder={0} /> : page}
      </Stack>
    </Page>
  );
}
