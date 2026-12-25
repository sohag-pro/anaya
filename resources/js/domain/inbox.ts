// The Inbox: one queue of what waits on the owner, from campaigns and reviews.

import type { IconName, SymbolHue } from '@anaya/ui';
import type { CardOption } from './campaigns.ts';

export const inboxGroups = ['all', 'questions', 'approvals', 'decisions', 'ready', 'failed', 'reviews'] as const;
export type InboxGroup = (typeof inboxGroups)[number];

export interface InboxItem {
  id: string;
  group: Exclude<InboxGroup, 'all'>;
  kind: string;
  cardId?: number;
  reviewId?: number;
  title: string;
  body: string;
  campaign: string | null;
  campaignId?: number;
  issue: string | null;
  repo: string;
  href: string;
  options: CardOption[];
  recommended?: string | null;
  createdAt: string;
}

export const groupLabel: Record<InboxGroup, string> = {
  all: 'Everything',
  questions: 'Questions',
  approvals: 'Approvals',
  decisions: 'Decisions',
  ready: 'Ready for you',
  failed: 'Failed',
  reviews: 'Reviews',
};

/** The icon and hue an item wears: the module it comes from. */
export function itemSymbol(item: Pick<InboxItem, 'group'>): { icon: IconName; hue: SymbolHue } {
  if (item.group === 'reviews') return { icon: 'reviews', hue: 'orange' };
  if (item.group === 'failed') return { icon: 'missions', hue: 'red' };
  if (item.group === 'questions') return { icon: 'question', hue: 'purple' };
  return { icon: 'missions', hue: 'purple' };
}

/** The filter's choices with their counts, leaving out empty groups other than the one picked. */
export function groupChoices(
  counts: Partial<Record<InboxGroup, number>>,
  total: number,
  picked: InboxGroup,
): { id: InboxGroup; label: string }[] {
  return inboxGroups
    .filter((group) => group === 'all' || group === picked || (counts[group] ?? 0) > 0)
    .map((group) => ({ id: group, label: `${groupLabel[group]} ${group === 'all' ? total : (counts[group] ?? 0)}` }));
}

/** The item's line: campaign, issue and repository. */
export function itemLine(item: Pick<InboxItem, 'campaign' | 'issue' | 'repo'>): string {
  return [item.campaign, item.issue, item.repo].filter(Boolean).join(' · ');
}

/** Options the Inbox can answer in place: those that ask for no words. The rest open the campaign. */
export function quickOptions(item: Pick<InboxItem, 'options'>): CardOption[] {
  return item.options.filter((option) => !option.text);
}
