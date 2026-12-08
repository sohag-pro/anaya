import { Icon } from '../src/index';

// @ts-expect-error unknown icon names fail the type check (§5.10)
<Icon name="rocket" />;
// @ts-expect-error unknown sizes fail the type check
<Icon name="inbox" size="huge" />;
