import { defineGallery } from '../../gallery';
import { Tab } from './Tab';
import { TabBar } from './TabBar';

// Badge arrives with Task 18, which swaps this stand-in for it.
const count = (value: string) => <span data-badge>{value}</span>;

const tabs = (
  <>
    <Tab id="overview" icon="overview" label="Overview" href="#overview" />
    <Tab id="inbox" icon="inbox" label="Inbox" href="#inbox" badge={count('3')} />
    <Tab id="missions" icon="missions" label="Missions" href="#missions" />
    <Tab id="assistant" icon="assistant" label="Assistant" href="#assistant" />
    <Tab id="more" icon="ellipsis" label="More" href="#more" />
  </>
);

export default [
  defineGallery({
    name: 'TabBar',
    options: TabBar.options,
    onBackdrop: true,
    render: () => <TabBar currentItemId="overview" items={tabs} />,
    extras: [
      {
        label: 'Inbox selected',
        render: () => <TabBar label="Inbox selected" currentItemId="inbox" items={tabs} />,
      },
    ],
  }),
];
