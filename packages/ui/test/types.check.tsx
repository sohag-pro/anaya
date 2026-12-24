import { Banner, Button, Card, Checkbox, Form, FormRow, FormSection, SearchField, Switch, TextArea, NumberField, SegmentedControl, Select, Columns, Icon, Link, Row, Stack, Surface, Text, TextField, gaps, ratios } from '../src/index';
import type { CardProps, GridProps, IconProps, Ratio, RowProps, StackProps, SurfaceProps, TextProps } from '../src/index';

// @ts-expect-error unknown icon names fail the type check (§5.10)
<Icon name="rocket" />;
// @ts-expect-error unknown sizes fail the type check
<Icon name="inbox" size="huge" />;
// @ts-expect-error unknown text variants fail the type check
<Text variant="huge">Hello</Text>;
// @ts-expect-error unknown text colors fail the type check
<Text color="blue">Hello</Text>;
// @ts-expect-error an icon-only button needs a label
<Button icon="plus" />;
// @ts-expect-error unknown button variants fail the type check
<Button variant="danger">Delete</Button>;
// @ts-expect-error buttons take no className
<Button className="x">Go</Button>;
// @ts-expect-error an icon-only button needs a non-empty label
<Button icon="plus" label="" />;
// @ts-expect-error a link needs children
<Link href="#" />;
// @ts-expect-error unknown link variants fail the type check
<Link variant="button" href="#">x</Link>;
// @ts-expect-error links take no className
<Link className="x" href="#">x</Link>;
// @ts-expect-error unknown gaps fail the type check
<Stack gap="huge">x</Stack>;
// @ts-expect-error unknown ratios fail the type check
<Columns ratio="9:9">x</Columns>;
// @ts-expect-error surfaces take no className
<Surface className="x">x</Surface>;
// @ts-expect-error cards take only section, article and div
<Card as="main">x</Card>;

export type Exported = [CardProps, GridProps, IconProps, RowProps, StackProps, SurfaceProps, TextProps, Ratio, typeof gaps, typeof ratios, typeof Row];

// @ts-expect-error search fields take no className
<SearchField className="x" aria-label="Search" />;
// @ts-expect-error unknown search field variants fail the type check
<SearchField variant="big" aria-label="Search" />;

<TextField label="Code" inputMode="numeric" autoComplete="one-time-code" maxLength={6} />;
// @ts-expect-error a text field needs a visible label
<TextField aria-label="Email" />;
// @ts-expect-error text fields take no className
<TextField className="x" label="Email" />;
// @ts-expect-error unknown text field types fail the type check
<TextField type="number" label="Age" />;

// @ts-expect-error a checkbox needs a visible label
<Checkbox aria-label="Stay signed in" />;
// @ts-expect-error checkboxes take no className
<Checkbox className="x">Stay signed in</Checkbox>;

// @ts-expect-error a form needs children
<Form />;
// @ts-expect-error forms take no className
<Form className="x">x</Form>;
// @ts-expect-error a form section takes no className
<FormSection className="x">x</FormSection>;
// @ts-expect-error unknown form row variants fail the type check
<FormRow variant="buttons">x</FormRow>;

// @ts-expect-error unknown banner tones fail the type check
<Banner tone="neutral">x</Banner>;
// @ts-expect-error a banner needs a message
<Banner tone="info" />;
// @ts-expect-error banners take no className
<Banner className="x">x</Banner>;

// @ts-expect-error a switch needs a visible label
<Switch aria-label="Show badges" />;
// @ts-expect-error switches take no className
<Switch className="x">Show badges</Switch>;

<TextArea label="Notes" rows={6} />;
// @ts-expect-error a text area needs a visible label
<TextArea aria-label="Notes" />;
// @ts-expect-error text areas take no className
<TextArea className="x" label="Notes" />;

<NumberField label="Remind me before" minValue={0} maxValue={120} step={5} formatOptions={{ style: 'unit', unit: 'minute' }} />;
// @ts-expect-error a number field needs a visible label
<NumberField aria-label="Guests" />;
// @ts-expect-error number fields take no className
<NumberField className="x" label="Guests" />;

<SegmentedControl label="Range" items={[{ id: 'day', label: 'Day', icon: 'calendar' }, { id: 'week', label: 'Week' }]} onSelectionChange={(key: string) => key} />;
// @ts-expect-error a segmented control needs a label, visible or not
<SegmentedControl items={[{ id: 'day', label: 'Day' }]} />;
// @ts-expect-error unknown icon names fail the type check
<SegmentedControl label="Range" items={[{ id: 'day', label: 'Day', icon: 'rocket' }]} />;
// @ts-expect-error segmented controls take no className
<SegmentedControl className="x" label="Range" items={[]} />;

<Select label="Reminder time" items={[{ id: '15m', label: '15 minutes' }]} onSelectionChange={(key: string | null) => key} />;
// @ts-expect-error a select needs a visible label
<Select aria-label="Reminder time" items={[]} />;
// @ts-expect-error selects take no className
<Select className="x" label="Reminder time" items={[]} />;
