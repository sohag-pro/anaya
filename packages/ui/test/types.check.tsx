import { Button, Icon, Text } from '../src/index';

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
