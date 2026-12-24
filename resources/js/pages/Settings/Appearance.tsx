import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Form,
  FormRow,
  FormSection,
  Page,
  PageHeader,
  SegmentedControl,
  Section,
  Select,
  Stack,
  Switch,
  accents,
  applySettings,
  type UiSettings,
} from '@anaya/ui';

interface Values {
  mode: UiSettings['appearance'];
  accent: UiSettings['accent'];
  text_size: UiSettings['textSize'];
  reduce_transparency: boolean;
  increase_contrast: boolean;
  reduce_motion: boolean;
}

interface Props {
  values: Values;
  appearance: UiSettings;
  status: string | null;
  errors: Partial<Record<keyof Values, string>>;
  [key: string]: unknown;
}

const modes = [
  { id: 'system', label: 'Automatic' },
  { id: 'light', label: 'Light' },
  { id: 'dark', label: 'Dark' },
];

const textSizes = [
  { id: 'smaller', label: 'Smaller' },
  { id: 'default', label: 'Default' },
  { id: 'larger', label: 'Larger' },
  { id: 'largest', label: 'Largest' },
];

const accentItems = accents.map((accent) => ({
  id: accent,
  label: accent[0]!.toUpperCase() + accent.slice(1),
}));

const toUi = (values: Values): UiSettings => ({
  appearance: values.mode,
  accent: values.accent,
  textSize: values.text_size,
  reduceTransparency: values.reduce_transparency,
  increaseContrast: values.increase_contrast,
  reduceMotion: values.reduce_motion,
});

/** Every change shows at once, then saves. */
export default function Appearance() {
  const { values, status, errors } = usePage<Props>().props;

  const change = <K extends keyof Values>(key: K, value: Values[K]) => {
    applySettings(toUi({ ...values, [key]: value }));
    router.put('/settings/appearance', { [key]: value }, { preserveScroll: true, preserveState: true });
  };

  return (
    <Page width="readable">
      <Head title="Appearance" />
      <PageHeader title="Appearance" />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        <Form aria-label="Appearance" validationErrors={errors}>
          <Stack gap="section">
            <Section title="Look">
              <FormSection>
                <FormRow>
                  <SegmentedControl
                    label="Appearance"
                    isLabelVisible
                    items={modes}
                    selectedKey={values.mode}
                    onSelectionChange={(key) => change('mode', key as Values['mode'])}
                  />
                </FormRow>
                <FormRow>
                  <Select
                    label="Accent color"
                    name="accent"
                    items={accentItems}
                    selectedKey={values.accent}
                    onSelectionChange={(key) => key && change('accent', key as Values['accent'])}
                  />
                </FormRow>
                <FormRow>
                  <SegmentedControl
                    label="Text size"
                    isLabelVisible
                    items={textSizes}
                    selectedKey={values.text_size}
                    onSelectionChange={(key) => change('text_size', key as Values['text_size'])}
                  />
                </FormRow>
              </FormSection>
            </Section>
            <Section title="Accessibility">
              <FormSection>
                <FormRow>
                  <Switch
                    isSelected={values.reduce_transparency}
                    onChange={(on) => change('reduce_transparency', on)}
                    description="Glass turns solid, so text sits on a plain background."
                  >
                    Reduce transparency
                  </Switch>
                </FormRow>
                <FormRow>
                  <Switch
                    isSelected={values.increase_contrast}
                    onChange={(on) => change('increase_contrast', on)}
                    description="Darker text and stronger borders."
                  >
                    Increase contrast
                  </Switch>
                </FormRow>
                <FormRow>
                  <Switch
                    isSelected={values.reduce_motion}
                    onChange={(on) => change('reduce_motion', on)}
                    description="Sheets and menus appear without sliding or scaling."
                  >
                    Reduce motion
                  </Switch>
                </FormRow>
              </FormSection>
            </Section>
          </Stack>
        </Form>
      </Stack>
    </Page>
  );
}
