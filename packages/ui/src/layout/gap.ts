export const gaps = ['2xs', 'xs', 'sm', 'md', 'lg', 'xl', '2xl', 'section', 'grid'] as const;
export type Gap = (typeof gaps)[number];
