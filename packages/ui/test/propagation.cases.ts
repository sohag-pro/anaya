import { vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { emulateMedia } from './css';

export interface PropagationCase {
  token: `--${string}`;
  sentinel: string; // '7px', 'rgb(1, 2, 3)', '0 0 0 7px rgb(1, 2, 3)', 'italic 600 21px/1 serif'
  component: string; // the gallery entry to render
  select: string; // every match must show the sentinel
  read: (el: Element) => string; // the computed value under test
  expected: string;
  unchanged?: string; // matches must keep the value they had before the sentinel
  setup?: () => Promise<void>; // viewport, hover and the like
}

/** Component tokens that have no case, each with the reason. Expected to stay empty. */
export const notTested: Record<`--${string}`, string> = {};

type Token = `--${string}`;

const style = (property: string) => (el: Element) => getComputedStyle(el).getPropertyValue(property);
const pseudo = (property: string, which: '::before' | '::after') => (el: Element) =>
  getComputedStyle(el, which).getPropertyValue(property);

const color = 'rgb(1, 2, 3)';
const length = '7px';
const font = 'italic 600 21px/1 serif';
const shadow = `0 0 0 7px ${color}`;
const shadowComputed = `${color} 0px 0px 0px 7px`;
const gradient = `linear-gradient(${color}, ${color})`;
const forcedOutline = `7px solid ${color}`;

const forcedColors = () => emulateMedia({ 'forced-colors': 'active' });

/** Hovers the first rendered button and waits for React Aria to mark it. */
const hoverFirstButton = async () => {
  const button = document.querySelector('[data-gallery-render] .a-button');
  if (!button) throw new Error('no button to hover');
  await userEvent.hover(button);
  await waitForHover(button);
};
async function waitForHover(button: Element): Promise<void> {
  for (let i = 0; i < 50; i++) {
    if (button.hasAttribute('data-hovered')) return;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw new Error('the button never reported hover');
}

/** Puts a child with the inset radius in every Surface that is not inset, so its computed radius shows --radius-inset. */
const addInsetProbes = async () => {
  for (const surface of document.querySelectorAll('[data-gallery-render] .a-surface:not([data-material="inset"])')) {
    const probe = document.createElement('div');
    probe.dataset.probe = '';
    probe.style.borderRadius = 'var(--radius-inset)';
    surface.append(probe);
  }
};

const insetProbe = (el: Element) => getComputedStyle(el.querySelector('[data-probe]')!).borderTopLeftRadius;

const radius = (token: Token, component: string, select: string, unchanged?: string): PropagationCase => ({
  token,
  sentinel: length,
  component,
  select,
  read: style('border-top-left-radius'),
  expected: length,
  unchanged,
});

/** Marks every Row of the extra-small and smallest gaps as a controls row, as a page of buttons would. */
const makeRowsControls = async () => {
  for (const row of document.querySelectorAll('[data-gallery-render] .a-row[data-gap="xs"], [data-gallery-render] .a-row[data-gap="2xs"]')) {
    row.setAttribute('data-controls', 'true');
  }
};

/** Puts a controls row of two small buttons next to the gallery's own buttons. */
const addControlsRow = async () => {
  await page.viewport(390, 844); // compact, where a small button's hit area reaches 6px past its edge
  const host = document.querySelector('[data-gallery-render]');
  const source = host?.querySelector('.a-button');
  if (!host || !source) throw new Error('no button to put in a controls row');
  const row = document.createElement('div');
  row.className = 'a-row';
  row.dataset.gap = 'sm';
  row.dataset.controls = 'true';
  for (let i = 0; i < 2; i++) {
    const button = source.cloneNode(true) as HTMLElement;
    button.dataset.size = 'sm';
    row.append(button);
  }
  host.append(row);
};

const layout: PropagationCase[] = [
  {
    token: '--row-controls-min-gap',
    sentinel: length,
    component: 'Row',
    select: '.a-row[data-controls]',
    read: style('column-gap'),
    expected: length,
    unchanged: '.a-row:not([data-controls])',
    setup: makeRowsControls,
  },
  { token: '--page-max-inline-size', sentinel: length, component: 'Page', select: '.a-page[data-width="full"]', read: style('max-inline-size'), expected: length },
  { token: '--page-readable-max-inline-size', sentinel: length, component: 'Page', select: '.a-page[data-width="readable"]', read: style('max-inline-size'), expected: length },
  { token: '--page-narrow-max-inline-size', sentinel: length, component: 'Page', select: '.a-page[data-width="narrow"]', read: style('max-inline-size'), expected: length },
  { token: '--page-padding-inline', sentinel: length, component: 'Page', select: '.a-page', read: style('padding-inline-start'), expected: length },
  { token: '--page-padding-start', sentinel: length, component: 'Page', select: '.a-page', read: style('padding-block-start'), expected: length },
  { token: '--page-padding-end', sentinel: length, component: 'Page', select: '.a-page', read: style('padding-block-end'), expected: length },
  {
    token: '--stack-gap',
    sentinel: length,
    component: 'Stack',
    select: '.a-stack[data-gap="md"]',
    read: style('row-gap'),
    expected: length,
    unchanged: '.a-stack:not([data-gap="md"])',
  },
  {
    token: '--row-gap',
    sentinel: length,
    component: 'Row',
    select: '.a-row[data-gap="sm"]',
    read: style('column-gap'),
    expected: length,
    unchanged: '.a-row:not([data-gap="sm"])',
  },
  { token: '--grid-gap', sentinel: length, component: 'Grid', select: '.a-grid[data-gap="grid"]', read: style('column-gap'), expected: length },
  ...(['sm', 'md', 'lg'] as const).map(
    (min): PropagationCase => ({
      token: `--grid-min-${min}`,
      // 25% leaves exactly 3 tracks in any grid whose minimum it sets. The page's own Grid min="lg" lays out
      // the gallery cells, so the lg case's unchanged set holds only because that chrome already has 3 columns
      // at the 1280px test viewport.
      sentinel: '25%',
      component: 'Grid',
      select: `.a-grid[data-min="${min}"]`,
      read: (el) => String(getComputedStyle(el).gridTemplateColumns.split(' ').length),
      expected: '3',
      unchanged: `.a-grid:not([data-min="${min}"])`,
    }),
  ),
  { token: '--columns-gap', sentinel: length, component: 'Columns', select: '.a-columns', read: style('column-gap'), expected: length },
  { token: '--columns-min', sentinel: length, component: 'Columns', select: '.a-columns-column', read: style('min-inline-size'), expected: `min(100%, ${length})` },
];

const icon: PropagationCase[] = [
  ...(['xs', 'sm', 'md', 'lg', 'xl'] as const).map(
    (size): PropagationCase => ({
      token: `--icon-size-${size}`,
      sentinel: length,
      component: 'Icon',
      select: `.a-icon[data-size="${size}"]`,
      read: style('inline-size'),
      expected: length,
      unchanged: `.a-icon[data-size]:not([data-size="${size}"])`,
    }),
  ),
  { token: '--icon-stroke-width', sentinel: length, component: 'Icon', select: '.a-icon', read: style('stroke-width'), expected: length },
  {
    // Reached through the "All glyphs" extra, whose icons have no size.
    token: '--icon-context-size',
    sentinel: length,
    component: 'Icon',
    select: '.a-icon:not([data-size])',
    read: style('inline-size'),
    expected: length,
    unchanged: '.a-icon[data-size]',
  },
];

const textVariants = [
  'large-title',
  'title-1',
  'title-2',
  'title-3',
  'headline',
  'body',
  'callout',
  'subheadline',
  'footnote',
  'caption',
  'caption-2',
] as const;

const text: PropagationCase[] = textVariants.flatMap((variant): PropagationCase[] => [
  {
    token: `--text-${variant}-font`,
    sentinel: font,
    component: 'Text',
    select: `.a-text[data-variant="${variant}"]`,
    read: style('font-size'),
    expected: '21px',
    unchanged: `.a-text:not([data-variant="${variant}"])`,
  },
  {
    token: `--text-${variant}-tracking`,
    sentinel: length,
    component: 'Text',
    select: `.a-text[data-variant="${variant}"]`,
    read: style('letter-spacing'),
    expected: length,
    unchanged: `.a-text:not([data-variant="${variant}"])`,
  },
]);

const materials = ['clear', 'regular', 'thick', 'inset', 'solid'] as const;

const surface: PropagationCase[] = [
  {
    // Inset Surfaces stand alone here, so they fall back to --surface-radius (ruling R13).
    token: '--surface-radius',
    sentinel: length,
    component: 'Surface',
    select: '.a-surface',
    read: style('border-top-left-radius'),
    expected: length,
  },
  {
    // Measured through a probe, because --radius-inset is a max() the browser leaves unevaluated.
    token: '--surface-nest-inset',
    // radius-card is 22px at the test viewport, so 22 - 10 leaves 12.
    sentinel: '10px',
    component: 'Surface',
    select: '.a-surface:not([data-material="inset"])',
    read: insetProbe,
    expected: '12px',
    setup: addInsetProbes,
  },
  {
    token: '--surface-rim',
    sentinel: gradient,
    component: 'Surface',
    select: '.a-surface:not([data-material="inset"])',
    read: pseudo('background-image', '::before'),
    expected: gradient,
  },
  {
    token: '--surface-rim-mask',
    sentinel: gradient,
    component: 'Surface',
    select: '.a-surface:not([data-material="inset"])',
    read: pseudo('mask-image', '::before'),
    expected: gradient,
  },
  {
    token: '--surface-rim-width',
    sentinel: length,
    component: 'Surface',
    select: '.a-surface:not([data-material="inset"])',
    read: pseudo('padding-top', '::before'),
    expected: length,
  },
  {
    token: '--surface-forced-outline',
    sentinel: forcedOutline,
    component: 'Surface',
    select: '.a-surface',
    read: style('outline-width'),
    expected: length,
    setup: forcedColors,
  },
  ...materials.flatMap((material): PropagationCase[] => {
    const own = `.a-surface[data-material="${material}"]`;
    const others = `.a-surface:not([data-material="${material}"])`;
    return [
      { token: `--surface-${material}-bg`, sentinel: color, component: 'Surface', select: own, read: style('background-color'), expected: color, unchanged: others },
      { token: `--surface-${material}-filter`, sentinel: 'blur(7px)', component: 'Surface', select: own, read: style('backdrop-filter'), expected: 'blur(7px)', unchanged: others },
      { token: `--surface-${material}-shadow`, sentinel: shadow, component: 'Surface', select: own, read: style('box-shadow'), expected: shadowComputed, unchanged: others },
    ];
  }),
];

const accent = '[data-tone="accent"]';
const critical = '[data-tone="critical"]';
const variantOf = (variant: string, tone = '') => `.a-button[data-variant="${variant}"]${tone}`;
const other = (variant: string) => `.a-button:not([data-variant="${variant}"])`;

const button: PropagationCase[] = [
  radius('--button-radius', 'Button', '.a-button'),
  radius('--radius-control', 'Button', '.a-button'),
  radius('--button-primary-radius', 'Button', variantOf('primary'), other('primary')),
  radius('--button-tinted-radius', 'Button', variantOf('tinted'), other('tinted')),
  radius('--button-secondary-radius', 'Button', variantOf('secondary'), other('secondary')),
  radius('--button-plain-radius', 'Button', variantOf('plain'), other('plain')),
  radius('--button-glass-radius', 'Button', variantOf('glass'), other('glass')),
  ...(['sm', 'md', 'lg'] as const).flatMap((size): PropagationCase[] => {
    const own = `.a-button[data-size="${size}"]`;
    const others = `.a-button:not([data-size="${size}"])`;
    return [
      { token: `--button-height-${size}`, sentinel: '41px', component: 'Button', select: own, read: style('block-size'), expected: '41px', unchanged: others },
      {
        token: `--button-padding-inline-${size}`,
        sentinel: length,
        component: 'Button',
        select: `${own}:not([data-icon-only])`,
        read: style('padding-inline-start'),
        expected: length,
        unchanged: `.a-button:not([data-icon-only]):not([data-size="${size}"])`,
      },
      {
        token: `--button-hit-inset-${size}`,
        sentinel: length,
        component: 'Button',
        select: own,
        read: pseudo('top', '::after'),
        expected: length,
        unchanged: others,
      },
    ];
  }),
  {
    token: '--button-neighbour-clearance',
    sentinel: length,
    component: 'Button',
    select: '.a-row[data-controls] > .a-button',
    read: pseudo('left', '::after'),
    // The row gap (8px) halved is 4px, so a 7px clearance puts the hit area 3px inside the button.
    expected: '3px',
    setup: addControlsRow,
  },
  {
    token: '--button-neighbour-share',
    sentinel: '0.25',
    component: 'Button',
    select: '.a-row[data-controls] > .a-button',
    read: pseudo('left', '::after'),
    // A quarter of the 8px gap is 2px, so the hit area sits 0.5px less 2px, 1.5px, outside the button.
    expected: '-1.5px',
    setup: addControlsRow,
  },
  { token: '--button-gap', sentinel: length, component: 'Button', select: '.a-button', read: style('column-gap'), expected: length },
  { token: '--button-font', sentinel: font, component: 'Button', select: '.a-button', read: style('font-size'), expected: '21px' },
  { token: '--button-tracking', sentinel: length, component: 'Button', select: '.a-button', read: style('letter-spacing'), expected: length },
  { token: '--button-icon-size', sentinel: length, component: 'Button', select: '.a-button .a-icon', read: style('inline-size'), expected: length },
  {
    token: '--button-hover-layer',
    sentinel: gradient,
    component: 'Button',
    select: '.a-button[data-hovered]',
    read: style('background-image'),
    expected: gradient,
    unchanged: '.a-button:not([data-hovered])',
    setup: hoverFirstButton,
  },
  {
    token: '--button-disabled-opacity',
    sentinel: '0.7',
    component: 'Button',
    select: '.a-button[data-disabled]',
    read: style('opacity'),
    expected: '0.7',
    unchanged: '.a-button:not([data-disabled])',
  },
  {
    token: '--button-forced-outline',
    sentinel: forcedOutline,
    component: 'Button',
    select: '.a-button',
    read: style('outline-width'),
    expected: length,
    setup: forcedColors,
  },
  // Primary
  {
    token: '--button-primary-bg',
    sentinel: color,
    component: 'Button',
    select: variantOf('primary', accent),
    read: style('background-color'),
    expected: color,
    unchanged: variantOf('primary', critical),
  },
  { token: '--button-primary-fg', sentinel: color, component: 'Button', select: variantOf('primary', accent), read: style('color'), expected: color, unchanged: variantOf('primary', critical) },
  { token: '--button-primary-shadow', sentinel: shadow, component: 'Button', select: variantOf('primary', accent), read: style('box-shadow'), expected: shadowComputed, unchanged: variantOf('primary', critical) },
  { token: '--accent-solid', sentinel: color, component: 'Button', select: variantOf('primary', accent), read: style('background-color'), expected: color, unchanged: critical },
  // Tinted
  { token: '--button-tinted-bg', sentinel: color, component: 'Button', select: variantOf('tinted', accent), read: style('background-color'), expected: color, unchanged: variantOf('tinted', critical) },
  { token: '--button-tinted-fg', sentinel: color, component: 'Button', select: variantOf('tinted', accent), read: style('color'), expected: color, unchanged: variantOf('tinted', critical) },
  {
    token: '--accent-ink',
    sentinel: color,
    component: 'Button',
    select: `${variantOf('tinted', accent)}, ${variantOf('plain', accent)}`,
    read: style('color'),
    expected: color,
  },
  // Secondary
  { token: '--button-secondary-bg', sentinel: color, component: 'Button', select: variantOf('secondary'), read: style('background-color'), expected: color, unchanged: other('secondary') },
  { token: '--button-secondary-fg', sentinel: color, component: 'Button', select: variantOf('secondary', accent), read: style('color'), expected: color, unchanged: variantOf('secondary', critical) },
  { token: '--button-secondary-shadow', sentinel: shadow, component: 'Button', select: variantOf('secondary'), read: style('box-shadow'), expected: shadowComputed, unchanged: other('secondary') },
  // Plain
  { token: '--button-plain-bg', sentinel: color, component: 'Button', select: variantOf('plain'), read: style('background-color'), expected: color, unchanged: other('plain') },
  { token: '--button-plain-fg', sentinel: color, component: 'Button', select: variantOf('plain', accent), read: style('color'), expected: color, unchanged: variantOf('plain', critical) },
  // Glass
  { token: '--button-glass-fg', sentinel: color, component: 'Button', select: variantOf('glass', accent), read: style('color'), expected: color, unchanged: variantOf('glass', critical) },
  // Critical tone
  { token: '--button-critical-primary-bg', sentinel: color, component: 'Button', select: variantOf('primary', critical), read: style('background-color'), expected: color, unchanged: variantOf('primary', accent) },
  { token: '--button-critical-primary-fg', sentinel: color, component: 'Button', select: variantOf('primary', critical), read: style('color'), expected: color, unchanged: variantOf('primary', accent) },
  { token: '--button-critical-primary-shadow', sentinel: shadow, component: 'Button', select: variantOf('primary', critical), read: style('box-shadow'), expected: shadowComputed, unchanged: variantOf('primary', accent) },
  { token: '--button-critical-tinted-bg', sentinel: color, component: 'Button', select: variantOf('tinted', critical), read: style('background-color'), expected: color, unchanged: variantOf('tinted', accent) },
  { token: '--button-critical-tinted-fg', sentinel: color, component: 'Button', select: variantOf('tinted', critical), read: style('color'), expected: color, unchanged: variantOf('tinted', accent) },
  {
    token: '--button-critical-fg',
    sentinel: color,
    component: 'Button',
    select: [`secondary`, 'plain', 'glass'].map((v) => variantOf(v, critical)).join(', '),
    read: style('color'),
    expected: color,
    unchanged: [`secondary`, 'plain', 'glass'].map((v) => variantOf(v, accent)).join(', '),
  },
];

const card: PropagationCase[] = [
  radius('--card-radius', 'Card', '.a-card'),
  { token: '--card-padding', sentinel: length, component: 'Card', select: '.a-card', read: style('padding-top'), expected: length },
  { token: '--card-gap', sentinel: length, component: 'Card', select: '.a-card', read: style('row-gap'), expected: length },
  { token: '--card-header-gap', sentinel: length, component: 'Card', select: '.a-card-header', read: style('column-gap'), expected: length },
  { token: '--card-header-text-basis', sentinel: length, component: 'Card', select: '.a-card-header-text', read: style('min-inline-size'), expected: length },
  { token: '--card-title-font', sentinel: font, component: 'Card', select: '.a-card-header-title', read: style('font-size'), expected: '21px', unchanged: '.a-card-header-subtitle' },
  { token: '--card-title-tracking', sentinel: length, component: 'Card', select: '.a-card-header-title', read: style('letter-spacing'), expected: length, unchanged: '.a-card-header-subtitle' },
  { token: '--card-title-color', sentinel: color, component: 'Card', select: '.a-card-header-title', read: style('color'), expected: color, unchanged: '.a-card-header-subtitle' },
  { token: '--card-subtitle-font', sentinel: font, component: 'Card', select: '.a-card-header-subtitle', read: style('font-size'), expected: '21px', unchanged: '.a-card-header-title' },
  { token: '--card-subtitle-tracking', sentinel: length, component: 'Card', select: '.a-card-header-subtitle', read: style('letter-spacing'), expected: length, unchanged: '.a-card-header-title' },
  { token: '--card-subtitle-color', sentinel: color, component: 'Card', select: '.a-card-header-subtitle', read: style('color'), expected: color, unchanged: '.a-card-header-title' },
  // System tokens the Card reads
  { token: '--material-regular', sentinel: color, component: 'Card', select: '.a-card', read: style('background-color'), expected: color },
];

const linkOwn = (variant: string) => `.a-link[data-variant="${variant}"]`;
const linkOther = (variant: string) => `.a-link:not([data-variant="${variant}"])`;

const link: PropagationCase[] = [
  radius('--link-radius', 'Link', '.a-link'),
  { token: '--link-gap', sentinel: length, component: 'Link', select: linkOwn('standalone'), read: style('column-gap'), expected: length },
  { token: '--link-icon-size', sentinel: length, component: 'Link', select: '.a-link .a-icon', read: style('inline-size'), expected: length },
  {
    token: '--link-disabled-opacity',
    sentinel: '0.7',
    component: 'Link',
    select: '.a-link[data-disabled]',
    read: style('opacity'),
    expected: '0.7',
    unchanged: '.a-link:not([data-disabled])',
  },
  { token: '--link-font-inline', sentinel: font, component: 'Link', select: linkOwn('inline'), read: style('font-size'), expected: '21px', unchanged: linkOther('inline') },
  { token: '--link-color-inline', sentinel: color, component: 'Link', select: linkOwn('inline'), read: style('color'), expected: color, unchanged: linkOther('inline') },
  { token: '--text-link', sentinel: color, component: 'Link', select: linkOwn('inline'), read: style('color'), expected: color, unchanged: linkOther('inline') },
  { token: '--link-underline', sentinel: length, component: 'Link', select: linkOwn('inline'), read: style('text-decoration-thickness'), expected: length },
  { token: '--link-font-standalone', sentinel: font, component: 'Link', select: linkOwn('standalone'), read: style('font-size'), expected: '21px', unchanged: linkOther('standalone') },
  { token: '--link-tracking-standalone', sentinel: length, component: 'Link', select: linkOwn('standalone'), read: style('letter-spacing'), expected: length, unchanged: linkOther('standalone') },
  { token: '--link-color-standalone', sentinel: color, component: 'Link', select: linkOwn('standalone'), read: style('color'), expected: color, unchanged: linkOther('standalone') },
];

const appShell: PropagationCase[] = [
  { token: '--app-shell-gap', sentinel: length, component: 'AppShell', select: '.a-app-shell', read: style('column-gap'), expected: length },
  { token: '--chrome-gap', sentinel: length, component: 'AppShell', select: '.a-app-shell', read: style('row-gap'), expected: length },
  { token: '--app-shell-inset', sentinel: length, component: 'AppShell', select: '.a-app-shell', read: style('padding-inline-start'), expected: length },
  { token: '--chrome-inset', sentinel: length, component: 'AppShell', select: '.a-app-shell', read: style('padding-block-start'), expected: length },
  {
    token: '--app-shell-sidebar-inline-size',
    sentinel: length,
    component: 'AppShell',
    select: '.a-app-shell-sidebar',
    read: style('inline-size'),
    expected: length,
  },
  { token: '--app-shell-block-size', sentinel: '40px', component: 'AppShell', select: '.a-app-shell', read: style('block-size'), expected: '40px' },
  {
    token: '--app-shell-background',
    sentinel: gradient,
    component: 'AppShell',
    select: '.a-app-shell',
    read: style('background-image'),
    expected: gradient,
  },
];

// System tokens that the spec's required rows name, beside the component rows.
/** Makes the sidebar float, as a medium shell does, so the insets it reads take effect. */
const floatSidebars = async () => {
  for (const el of document.querySelectorAll('[data-gallery-render] .a-sidebar')) el.setAttribute('data-floating', '');
};

const sidebarItem = '.a-sidebar-item';
const sidebarCurrent = '.a-sidebar-item[aria-current="page"]';
const sidebarOther = '.a-sidebar-item:not([aria-current="page"])';

const sidebar: PropagationCase[] = [
  { token: '--sidebar-inline-size', sentinel: '180px', component: 'Sidebar', select: '.a-sidebar', read: style('inline-size'), expected: '180px' },
  { token: '--sidebar-inset', sentinel: length, component: 'Sidebar', select: '.a-sidebar', read: style('inset-inline-start'), expected: length, setup: floatSidebars },
  { token: '--sidebar-inset', sentinel: length, component: 'Sidebar', select: '.a-sidebar', read: style('inset-block-start'), expected: length, setup: floatSidebars },
  radius('--sidebar-radius', 'Sidebar', '.a-sidebar'),
  { token: '--sidebar-padding-block', sentinel: length, component: 'Sidebar', select: '.a-sidebar', read: style('padding-top'), expected: length },
  { token: '--sidebar-padding-inline', sentinel: length, component: 'Sidebar', select: '.a-sidebar', read: style('padding-left'), expected: length },
  { token: '--sidebar-gap', sentinel: length, component: 'Sidebar', select: '.a-sidebar', read: style('row-gap'), expected: length },
  { token: '--sidebar-group-gap', sentinel: length, component: 'Sidebar', select: '.a-sidebar-items', read: style('row-gap'), expected: length },
  { token: '--sidebar-group-label-color', sentinel: color, component: 'Sidebar', select: '.a-sidebar-group-label', read: style('color'), expected: color },
  { token: '--sidebar-separator-color', sentinel: color, component: 'Sidebar', select: '.a-sidebar-separator', read: style('border-top-color'), expected: color },
  { token: '--sidebar-separator-width', sentinel: length, component: 'Sidebar', select: '.a-sidebar-separator', read: style('border-top-width'), expected: length },
  radius('--sidebar-item-radius', 'Sidebar', sidebarItem),
  { token: '--sidebar-item-padding-inline', sentinel: length, component: 'Sidebar', select: sidebarItem, read: style('padding-left'), expected: length },
  { token: '--sidebar-item-padding-block', sentinel: length, component: 'Sidebar', select: sidebarItem, read: style('padding-top'), expected: length },
  { token: '--sidebar-item-gap', sentinel: length, component: 'Sidebar', select: sidebarItem, read: style('column-gap'), expected: length },
  { token: '--sidebar-item-min-block-size', sentinel: '70px', component: 'Sidebar', select: sidebarItem, read: style('min-height'), expected: '70px' },
  { token: '--sidebar-item-color', sentinel: color, component: 'Sidebar', select: sidebarOther, read: style('color'), expected: color, unchanged: sidebarCurrent },
  { token: '--sidebar-item-color-selected', sentinel: color, component: 'Sidebar', select: sidebarCurrent, read: style('color'), expected: color, unchanged: sidebarOther },
  { token: '--sidebar-item-bg-selected', sentinel: color, component: 'Sidebar', select: sidebarCurrent, read: style('background-color'), expected: color, unchanged: sidebarOther },
  { token: '--sidebar-item-icon-size', sentinel: length, component: 'Sidebar', select: '.a-sidebar-item .a-icon', read: style('inline-size'), expected: length },
  { token: '--sidebar-item-label-lines', sentinel: '1', component: 'Sidebar', select: '.a-sidebar-item-label', read: style('-webkit-line-clamp'), expected: '1' },
];

const secondGroup = '.a-toolbar-group + .a-toolbar-group';

const toolbar: PropagationCase[] = [
  radius('--toolbar-radius', 'Toolbar', '.a-toolbar'),
  { token: '--toolbar-padding-block', sentinel: length, component: 'Toolbar', select: '.a-toolbar', read: style('padding-top'), expected: length },
  { token: '--toolbar-padding-inline', sentinel: length, component: 'Toolbar', select: '.a-toolbar', read: style('padding-left'), expected: length },
  { token: '--toolbar-gap', sentinel: length, component: 'Toolbar', select: '.a-toolbar > .a-row', read: style('column-gap'), expected: length },
  { token: '--toolbar-min-block-size', sentinel: '70px', component: 'Toolbar', select: '.a-toolbar', read: style('min-height'), expected: '70px' },
  { token: '--toolbar-group-gap', sentinel: length, component: 'Toolbar', select: secondGroup, read: style('padding-left'), expected: length },
  { token: '--toolbar-group-separator', sentinel: color, component: 'Toolbar', select: secondGroup, read: style('border-left-color'), expected: color },
  { token: '--toolbar-group-separator-width', sentinel: length, component: 'Toolbar', select: secondGroup, read: style('border-left-width'), expected: length },
];

const glassField = '.a-search-field[data-variant="glass"]';
const inlineField = '.a-search-field[data-variant="inline"]';
const regularViewport = () => page.viewport(1280, 800);
const compactViewport = () => page.viewport(390, 800);

const searchField: PropagationCase[] = [
  radius('--search-field-radius', 'SearchField', '.a-search-field'),
  { token: '--search-field-min-block-size', sentinel: '70px', component: 'SearchField', select: '.a-search-field', read: style('min-height'), expected: '70px' },
  { token: '--search-field-glass-inline-size-regular', sentinel: '150px', component: 'SearchField', select: glassField, read: style('width'), expected: '150px', setup: regularViewport },
  { token: '--search-field-glass-inline-size-compact', sentinel: '60px', component: 'SearchField', select: glassField, read: style('width'), expected: '60px', setup: compactViewport },
  { token: '--search-field-padding-inline', sentinel: length, component: 'SearchField', select: inlineField, read: style('padding-left'), expected: length },
  { token: '--search-field-gap', sentinel: length, component: 'SearchField', select: '.a-search-field', read: style('column-gap'), expected: length },
  { token: '--search-field-icon-size', sentinel: length, component: 'SearchField', select: '.a-search-field .a-icon', read: style('inline-size'), expected: length },
  { token: '--search-field-bg-glass', sentinel: color, component: 'SearchField', select: glassField, read: style('background-color'), expected: color, unchanged: inlineField, setup: regularViewport },
  { token: '--search-field-border-width', sentinel: length, component: 'SearchField', select: '.a-search-field', read: style('border-left-width'), expected: length },
  { token: '--search-field-border-inline', sentinel: color, component: 'SearchField', select: inlineField, read: style('border-left-color'), expected: color, unchanged: glassField },
  { token: '--search-field-color', sentinel: color, component: 'SearchField', select: '.a-search-field', read: style('color'), expected: color },
  { token: '--search-field-placeholder-color', sentinel: color, component: 'SearchField', select: '.a-search-field-input', read: (el) => getComputedStyle(el, '::placeholder').getPropertyValue('color'), expected: color },
];

const tabCurrent = '.a-tab[aria-current="page"]';
const tabOther = '.a-tab:not([aria-current="page"])';

const tabBar: PropagationCase[] = [
  radius('--tab-bar-radius', 'TabBar', '.a-tab-bar'),
  { token: '--tab-bar-inset-block-end', sentinel: length, component: 'TabBar', select: '.a-tab-bar', read: style('padding-bottom'), expected: '13px' },
  { token: '--tab-bar-keyboard-inset', sentinel: length, component: 'TabBar', select: '.a-tab-bar', read: style('margin-bottom'), expected: length },
  { token: '--tab-bar-padding-block', sentinel: length, component: 'TabBar', select: '.a-tab-bar', read: style('padding-top'), expected: length },
  { token: '--tab-bar-padding-inline', sentinel: length, component: 'TabBar', select: '.a-tab-bar', read: style('padding-left'), expected: length },
  { token: '--tab-bar-min-block-size', sentinel: '70px', component: 'TabBar', select: '.a-tab-bar', read: style('min-height'), expected: '70px' },
  { token: '--tab-bar-gap', sentinel: length, component: 'TabBar', select: '.a-tab-bar-list', read: style('column-gap'), expected: length },
  { token: '--tab-color', sentinel: color, component: 'TabBar', select: tabOther, read: style('color'), expected: color, unchanged: tabCurrent },
  { token: '--tab-color-selected', sentinel: color, component: 'TabBar', select: tabCurrent, read: style('color'), expected: color, unchanged: tabOther },
  { token: '--tab-icon-size', sentinel: length, component: 'TabBar', select: '.a-tab .a-icon', read: style('inline-size'), expected: length },
  { token: '--tab-label-font', sentinel: font, component: 'TabBar', select: '.a-tab-label', read: style('font-size'), expected: '21px' },
];

const scrollEdge: PropagationCase[] = [
  { token: '--scroll-edge-blur', sentinel: length, component: 'ScrollEdge', select: '.a-scroll-edge', read: style('backdrop-filter'), expected: 'blur(7px)' },
  { token: '--scroll-edge-mask', sentinel: gradient, component: 'ScrollEdge', select: '.a-scroll-edge', read: style('mask-image'), expected: gradient },
];

const pageHeader: PropagationCase[] = [
  { token: '--page-header-gap', sentinel: length, component: 'PageHeader', select: '.a-page-header-text', read: style('row-gap'), expected: length },
  { token: '--page-header-padding-block', sentinel: length, component: 'PageHeader', select: '.a-page-header', read: style('padding-block-start'), expected: length },
  { token: '--page-header-title-font', sentinel: font, component: 'PageHeader', select: '.a-page-header-title', read: style('font-size'), expected: '21px' },
  { token: '--page-header-title-tracking', sentinel: length, component: 'PageHeader', select: '.a-page-header-title', read: style('letter-spacing'), expected: length },
  { token: '--page-header-subtitle-color', sentinel: color, component: 'PageHeader', select: '.a-page-header-subtitle', read: style('color'), expected: color },
  { token: '--page-header-actions-min-inline-size', sentinel: length, component: 'PageHeader', select: '.a-page-header-actions', read: style('min-inline-size'), expected: length },
  { token: '--page-header-title-reserve-compact', sentinel: length, component: 'PageHeader', select: '.a-page-header-title', read: style('padding-inline-end'), expected: length, setup: compactViewport },
];

const regularSheet = '.a-sheet-scrim[data-density="regular"]';
const compactSheet = '.a-sheet-scrim[data-density="compact"]';
const sheet: PropagationCase[] = [
  { token: '--sheet-preview-block-size', sentinel: length, component: 'Sheet', select: '.a-sheet-preview', read: style('block-size'), expected: length },
  { token: '--sheet-max-block-size', sentinel: length, component: 'Sheet', select: `${regularSheet} .a-sheet`, read: style('max-block-size'), expected: length },
  { token: '--sheet-handle-inline-size', sentinel: length, component: 'Sheet', select: `${compactSheet} .a-sheet-drag-handle`, read: style('inline-size'), expected: length },
  { token: '--sheet-handle-block-size', sentinel: length, component: 'Sheet', select: `${compactSheet} .a-sheet-drag-handle`, read: style('block-size'), expected: length },
  { token: '--sheet-handle-margin-block-start', sentinel: length, component: 'Sheet', select: `${compactSheet} .a-sheet-drag-handle`, read: style('margin-block-start'), expected: length },
  { token: '--sheet-handle-radius', sentinel: length, component: 'Sheet', select: `${compactSheet} .a-sheet-drag-handle`, read: style('border-top-left-radius'), expected: length },
  { token: '--sheet-handle-color', sentinel: color, component: 'Sheet', select: `${compactSheet} .a-sheet-drag-handle`, read: style('background-color'), expected: color },
  { token: '--sheet-radius', sentinel: length, component: 'Sheet', select: `${regularSheet} .a-sheet`, read: style('border-top-left-radius'), expected: length },
  { token: '--sheet-radius-compact-top', sentinel: length, component: 'Sheet', select: '.a-sheet-scrim[data-density="compact"] .a-sheet', read: style('border-top-left-radius'), expected: length },
  ...(['sm', 'md', 'lg'] as const).map(
    (size): PropagationCase => ({
      token: `--sheet-max-inline-size-regular-${size}`,
      sentinel: length,
      component: 'Sheet',
      select: `${regularSheet}[data-size="${size}"] .a-sheet`,
      read: style('max-inline-size'),
      expected: length,
    }),
  ),
  { token: '--sheet-padding-block', sentinel: length, component: 'Sheet', select: '.a-sheet-header', read: style('padding-block-start'), expected: length },
  { token: '--sheet-padding-inline', sentinel: length, component: 'Sheet', select: '.a-sheet-body', read: style('padding-inline-start'), expected: length },
  { token: '--sheet-gap', sentinel: length, component: 'Sheet', select: '.a-sheet-dialog', read: style('row-gap'), expected: length },
  { token: '--sheet-scrim', sentinel: color, component: 'Sheet', select: '.a-sheet-scrim', read: style('background-color'), expected: color },
  { token: '--sheet-scrim-blur', sentinel: length, component: 'Sheet', select: '.a-sheet-scrim', read: style('backdrop-filter'), expected: 'blur(7px)' },
];

const hoverFirstMenuItem = async () => {
  let item: Element | null = null;
  for (let i = 0; i < 50 && !item; i++) {
    item = document.querySelector('[data-gallery-render] .a-menu-item');
    if (!item) await new Promise((resolve) => setTimeout(resolve, 20));
  }
  if (!item) throw new Error('no menu item to hover');
  await userEvent.hover(item);
  await waitForHover(item);
};

const menuItem = '.a-menu-item';
const waitForMenuItem = async (selector: string): Promise<Element> => {
  for (let i = 0; i < 50; i++) {
    const found = document.querySelector(`[data-gallery-render] ${selector}`);
    if (found) return found;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw new Error(`no ${selector}`);
};
/** Presses Enter on the destructive item to show its confirm state. */
const pendMenuItem = async () => {
  const item = (await waitForMenuItem('.a-menu-item[data-destructive]')) as HTMLElement;
  // React Aria may still move focus to the menu after it mounts, which would blur the item and drop the
  // confirm state, so focus the item until it keeps focus, then press Enter.
  for (let i = 0; i < 50 && document.activeElement !== item; i++) {
    item.focus();
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  await userEvent.keyboard('{Enter}');
  await waitForMenuItem('.a-menu-item[data-pending-confirm]');
};
/** Marks an item disabled, as a disabled row would render. */
const disableMenuItem = async () => {
  (await waitForMenuItem('.a-menu-item')).setAttribute('data-disabled', 'true');
};
const menu: PropagationCase[] = [
  { token: '--menu-radius', sentinel: length, component: 'Menu', select: '.a-menu', read: style('border-top-left-radius'), expected: length },
  { token: '--menu-padding-block', sentinel: length, component: 'Menu', select: '.a-menu-list', read: style('padding-block-start'), expected: length },
  { token: '--menu-min-inline-size', sentinel: '777px', component: 'Menu', select: '.a-menu', read: style('min-inline-size'), expected: '777px' },
  { token: '--menu-item-radius', sentinel: length, component: 'Menu', select: menuItem, read: style('border-top-left-radius'), expected: length },
  { token: '--menu-item-padding-inline', sentinel: length, component: 'Menu', select: menuItem, read: style('padding-inline-start'), expected: length },
  { token: '--menu-item-padding-block', sentinel: length, component: 'Menu', select: menuItem, read: style('padding-block-start'), expected: length },
  { token: '--menu-item-gap', sentinel: length, component: 'Menu', select: menuItem, read: style('column-gap'), expected: length },
  { token: '--menu-item-icon-size', sentinel: length, component: 'Menu', select: `${menuItem} .a-icon`, read: style('inline-size'), expected: length },
  { token: '--menu-item-color', sentinel: color, component: 'Menu', select: `${menuItem}:not([data-destructive])`, read: style('color'), expected: color },
  { token: '--menu-item-color-destructive', sentinel: color, component: 'Menu', select: `${menuItem}[data-destructive]`, read: style('color'), expected: color },
  { token: '--menu-item-bg-hover', sentinel: color, component: 'Menu', select: `${menuItem}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverFirstMenuItem },
  { token: '--menu-item-bg-pending', sentinel: color, component: 'Menu', select: `${menuItem}[data-pending-confirm]`, read: style('background-color'), expected: color, setup: pendMenuItem },
  { token: '--menu-item-shortcut-color', sentinel: color, component: 'Menu', select: '.a-menu-item-shortcut', read: style('color'), expected: color },
  { token: '--menu-item-disabled-opacity', sentinel: '0.7', component: 'Menu', select: `${menuItem}[data-disabled]`, read: style('opacity'), expected: '0.7', setup: disableMenuItem },
];

const paletteRendered = async () => {
  await waitForMenuItem('.a-command-palette-item');
};
const paletteCompact = async () => {
  await page.viewport(390, 844);
  await paletteRendered();
};
/** Marks the palette as entering again, so its enter animation runs and can be read. */
const paletteEntering = async () => {
  const palette = await waitForMenuItem('.a-command-palette');
  palette.removeAttribute('data-entering');
  await new Promise((resolve) => requestAnimationFrame(resolve));
  palette.setAttribute('data-entering', 'true');
};
const hoverFirstPaletteItem = async () => {
  const item = await waitForMenuItem('.a-command-palette-item');
  await userEvent.hover(item);
  await waitForHover(item);
};
/** Types a query that matches nothing, so the palette shows its empty text. */
const paletteEmpty = async () => {
  const input = (await waitForMenuItem('.a-command-palette-input')) as HTMLInputElement;
  await userEvent.type(input, 'zzz');
  await waitForMenuItem('.a-command-palette-empty');
};
const paletteEnterKeyframe = (property: 'translate') => (el: Element) =>
  String((el.getAnimations()[0]!.effect as KeyframeEffect).getKeyframes()[0]![property]);
const paletteItem = '.a-command-palette-item';
const commandPalette: PropagationCase[] = [
  { token: '--command-palette-inline-size', sentinel: '333px', component: 'CommandPalette', select: '.a-command-palette', read: style('max-inline-size'), expected: '333px', setup: paletteRendered },
  { token: '--command-palette-max-block-size', sentinel: length, component: 'CommandPalette', select: '.a-command-palette', read: style('max-block-size'), expected: length, setup: paletteRendered },
  { token: '--command-palette-offset-block-start', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-scrim', read: style('padding-block-start'), expected: length, setup: paletteRendered },
  { token: '--command-palette-inset-compact', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-scrim', read: style('padding-inline-start'), expected: length, setup: paletteCompact },
  { token: '--command-palette-radius', sentinel: length, component: 'CommandPalette', select: '.a-command-palette', read: style('border-top-left-radius'), expected: length, setup: paletteRendered },
  { token: '--command-palette-padding', sentinel: length, component: 'CommandPalette', select: '.a-command-palette', read: style('padding-block-start'), expected: length, setup: paletteRendered },
  { token: '--command-palette-gap', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-dialog', read: style('row-gap'), expected: length, setup: paletteRendered },
  { token: '--command-palette-scrim', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-scrim', read: style('background-color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-scrim-blur', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-scrim', read: style('backdrop-filter'), expected: 'blur(7px)', setup: paletteRendered },
  { token: '--command-palette-enter-duration', sentinel: '777ms', component: 'CommandPalette', select: '.a-command-palette[data-entering]', read: style('animation-duration'), expected: '0.777s', setup: paletteEntering },
  { token: '--command-palette-enter-easing', sentinel: 'linear', component: 'CommandPalette', select: '.a-command-palette[data-entering]', read: style('animation-timing-function'), expected: 'linear', setup: paletteEntering },
  { token: '--command-palette-enter-offset', sentinel: length, component: 'CommandPalette', select: '.a-command-palette[data-entering]', read: paletteEnterKeyframe('translate'), expected: `0px ${length}`, setup: paletteEntering },
  { token: '--command-palette-field-min-block-size', sentinel: '77px', component: 'CommandPalette', select: '.a-command-palette-field', read: style('min-block-size'), expected: '77px', setup: paletteRendered },
  { token: '--command-palette-field-padding-inline', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-field', read: style('padding-inline-start'), expected: length, setup: paletteRendered },
  { token: '--command-palette-field-gap', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-field', read: style('column-gap'), expected: length, setup: paletteRendered },
  { token: '--command-palette-field-icon-size', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-field > .a-icon', read: style('inline-size'), expected: length, setup: paletteRendered },
  { token: '--command-palette-field-font', sentinel: font, component: 'CommandPalette', select: '.a-command-palette-input', read: style('font-size'), expected: '21px', setup: paletteRendered },
  { token: '--command-palette-field-color', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-field', read: style('color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-field-placeholder-color', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-field > .a-icon', read: style('color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-field-separator', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-field', read: style('border-bottom-color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-field-separator-width', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-field', read: style('border-bottom-width'), expected: length, setup: paletteRendered },
  { token: '--command-palette-header-font', sentinel: font, component: 'CommandPalette', select: '.a-command-palette-header', read: style('font-size'), expected: '21px', setup: paletteRendered },
  { token: '--command-palette-header-color', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-header', read: style('color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-header-padding-inline', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-header', read: style('padding-inline-start'), expected: length, setup: paletteRendered },
  { token: '--command-palette-header-padding-block', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-header', read: style('padding-block-start'), expected: length, setup: paletteRendered },
  { token: '--command-palette-item-min-block-size', sentinel: '77px', component: 'CommandPalette', select: paletteItem, read: style('min-block-size'), expected: '77px', setup: paletteRendered },
  { token: '--command-palette-item-padding-inline', sentinel: length, component: 'CommandPalette', select: paletteItem, read: style('padding-inline-start'), expected: length, setup: paletteRendered },
  { token: '--command-palette-item-gap', sentinel: length, component: 'CommandPalette', select: paletteItem, read: style('column-gap'), expected: length, setup: paletteRendered },
  { token: '--command-palette-item-radius', sentinel: length, component: 'CommandPalette', select: paletteItem, read: style('border-top-left-radius'), expected: length, setup: paletteRendered },
  { token: '--command-palette-item-color', sentinel: color, component: 'CommandPalette', select: paletteItem, read: style('color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-item-bg-focus', sentinel: color, component: 'CommandPalette', select: `${paletteItem}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverFirstPaletteItem },
  { token: '--command-palette-item-icon-size', sentinel: length, component: 'CommandPalette', select: `${paletteItem} > .a-icon`, read: style('inline-size'), expected: length, setup: paletteRendered },
  { token: '--command-palette-item-detail-color', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-item-detail', read: style('color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-item-detail-font', sentinel: font, component: 'CommandPalette', select: '.a-command-palette-item-detail', read: style('font-size'), expected: '21px', setup: paletteRendered },
  { token: '--command-palette-item-shortcut-color', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-item-shortcut', read: style('color'), expected: color, setup: paletteRendered },
  { token: '--command-palette-empty-color', sentinel: color, component: 'CommandPalette', select: '.a-command-palette-empty', read: style('color'), expected: color, setup: paletteEmpty },
  { token: '--command-palette-empty-padding-block', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-empty', read: style('padding-block-start'), expected: length, setup: paletteEmpty },
  { token: '--command-palette-preview-block-size', sentinel: length, component: 'CommandPalette', select: '.a-command-palette-preview', read: style('block-size'), expected: length },
];

const symbol: PropagationCase[] = [
  { token: '--symbol-radius-ratio', sentinel: '0.5', component: 'Symbol', select: '.a-symbol[data-shape="squircle"][data-size="md"]', read: style('border-top-left-radius'), expected: '14px' },
  { token: '--symbol-glyph-color', sentinel: color, component: 'Symbol', select: '.a-symbol', read: style('color'), expected: color },
  { token: '--symbol-glyph-stroke', sentinel: '3', component: 'Symbol', select: '.a-symbol .a-icon', read: style('stroke-width'), expected: '3px' },
  { token: '--symbol-shadow', sentinel: shadow, component: 'Symbol', select: '.a-symbol', read: style('box-shadow'), expected: shadowComputed },
];

const dot: PropagationCase[] = [
  { token: '--dot-size', sentinel: length, component: 'Dot', select: '.a-dot', read: style('inline-size'), expected: length },
  { token: '--dot-live-opacity-low', sentinel: '0.7', component: 'Dot', select: '.a-dot[data-live]', read: (el) => String((el.getAnimations()[0]!.effect as KeyframeEffect).getKeyframes()[1]!.opacity), expected: '0.7' },
  { token: '--dot-live-duration', sentinel: '777ms', component: 'Dot', select: '.a-dot[data-live]', read: style('animation-duration'), expected: '0.777s' },
  { token: '--dot-live-easing', sentinel: 'linear', component: 'Dot', select: '.a-dot[data-live]', read: style('animation-timing-function'), expected: 'linear' },
];

const logo: PropagationCase[] = [
  { token: '--logo-height-small', sentinel: length, component: 'Logo', select: '.a-logo[data-size="small"]', read: style('block-size'), expected: length },
  { token: '--logo-height-medium', sentinel: length, component: 'Logo', select: '.a-logo[data-size="medium"]', read: style('block-size'), expected: length },
  { token: '--logo-height-large', sentinel: length, component: 'Logo', select: '.a-logo[data-size="large"]', read: style('block-size'), expected: length },
];

const qrCode: PropagationCase[] = [
  { token: '--qr-code-size', sentinel: length, component: 'QrCode', select: '.a-qr-code', read: style('inline-size'), expected: length },
  { token: '--qr-code-padding', sentinel: length, component: 'QrCode', select: '.a-qr-code', read: style('padding-top'), expected: length },
  { token: '--qr-code-radius', sentinel: length, component: 'QrCode', select: '.a-qr-code', read: style('border-top-left-radius'), expected: length },
  { token: '--qr-code-background', sentinel: color, component: 'QrCode', select: '.a-qr-code', read: style('background-color'), expected: color },
  { token: '--qr-code-ink', sentinel: color, component: 'QrCode', select: '.a-qr-code', read: style('color'), expected: color },
];

const dotForced: PropagationCase = { token: '--dot-forced-fill', sentinel: color, component: 'Dot', select: '.a-dot', read: style('background-color'), expected: color, setup: forcedColors };
const badgeForced: PropagationCase = { token: '--badge-forced-border', sentinel: forcedOutline, component: 'Badge', select: '.a-badge', read: style('border-top-width'), expected: length, setup: forcedColors };

const badge: PropagationCase[] = [
  { token: '--badge-min-size', sentinel: '77px', component: 'Badge', select: '.a-badge', read: style('min-inline-size'), expected: '77px' },
  { token: '--badge-padding-inline', sentinel: length, component: 'Badge', select: '.a-badge', read: style('padding-inline-start'), expected: length },
  { token: '--badge-radius', sentinel: length, component: 'Badge', select: '.a-badge', read: style('border-top-left-radius'), expected: length },
  { token: '--badge-font', sentinel: font, component: 'Badge', select: '.a-badge', read: style('font-size'), expected: '21px' },
  { token: '--badge-color', sentinel: color, component: 'Badge', select: '.a-badge', read: style('color'), expected: color },
  { token: '--badge-bg-neutral', sentinel: color, component: 'Badge', select: '.a-badge[data-tone="neutral"]', read: style('background-color'), expected: color, unchanged: '.a-badge[data-tone="critical"]' },
  { token: '--badge-bg-critical', sentinel: color, component: 'Badge', select: '.a-badge[data-tone="critical"]', read: style('background-color'), expected: color, unchanged: '.a-badge[data-tone="neutral"]' },
];

const separator: PropagationCase[] = [
  { token: '--separator-color', sentinel: color, component: 'Separator', select: '.a-separator', read: style('border-top-color'), expected: color },
  { token: '--separator-thickness', sentinel: length, component: 'Separator', select: '.a-separator', read: style('border-top-width'), expected: length },
  { token: '--separator-inset', sentinel: length, component: 'Separator', select: '.a-separator[data-inset="inline"]', read: style('margin-inline-start'), expected: length, unchanged: '.a-separator[data-inset="none"]' },
];

const section: PropagationCase[] = [
  { token: '--section-gap', sentinel: length, component: 'Section', select: '.a-section', read: style('row-gap'), expected: length },
  { token: '--section-title-font', sentinel: font, component: 'Section', select: '.a-section-title', read: style('font-size'), expected: '21px' },
  { token: '--section-title-color', sentinel: color, component: 'Section', select: '.a-section-title', read: style('color'), expected: color },
  { token: '--section-count-color', sentinel: color, component: 'Section', select: '.a-section-count', read: style('color'), expected: color },
];

const hoverFirstInteractiveRow = async () => {
  const row = document.querySelector('[data-gallery-render] .a-list-row[data-interactive]');
  if (!row) throw new Error('no interactive row to hover');
  await userEvent.hover(row);
  await waitForHover(row);
};

const hoverFirstLinkedTile = async () => {
  const tile = document.querySelector('[data-gallery-render] .a-tile[data-interactive]');
  if (!tile) throw new Error('no linked tile to hover');
  await userEvent.hover(tile);
  await waitForHover(tile);
};

const focusFirstInteractiveRow = async () => {
  const row = document.querySelector<HTMLElement>('[data-gallery-render] .a-list-row[data-interactive]');
  if (!row) throw new Error('no interactive row to focus');
  await userEvent.keyboard('{Tab}');
  for (let i = 0; i < 20 && !row.hasAttribute('data-focus-visible'); i++) await userEvent.keyboard('{Tab}');
};

const list: PropagationCase[] = [
  { token: '--list-row-min-block-size', sentinel: '77px', component: 'List', select: '.a-list-row', read: style('min-block-size'), expected: '77px' },
  { token: '--list-row-padding-inline', sentinel: length, component: 'List', select: '.a-list-row', read: style('padding-inline-start'), expected: length },
  { token: '--list-row-padding-block', sentinel: length, component: 'List', select: '.a-list-row', read: style('padding-block-start'), expected: length },
  { token: '--list-row-gap', sentinel: length, component: 'List', select: '.a-list-row', read: style('column-gap'), expected: length },
  { token: '--list-row-divider', sentinel: color, component: 'List', select: '.a-list[data-dividers="hairline"] > .a-list-item + .a-list-item', read: style('border-top-color'), expected: color },
  { token: '--list-row-divider-width', sentinel: length, component: 'List', select: '.a-list[data-dividers="hairline"] > .a-list-item + .a-list-item', read: style('border-top-width'), expected: length },
  { token: '--list-row-focus-offset', sentinel: length, component: 'List', select: '.a-list-row[data-interactive][data-focus-visible]', read: style('outline-offset'), expected: length, setup: focusFirstInteractiveRow },
  { token: '--list-row-bg-hover', sentinel: color, component: 'List', select: '.a-list-row[data-interactive][data-hovered]', read: style('background-color'), expected: color, setup: hoverFirstInteractiveRow },
];

const tile: PropagationCase[] = [
  { token: '--tile-padding-block', sentinel: length, component: 'Tile', select: '.a-tile', read: style('padding-block-start'), expected: length },
  { token: '--tile-padding-inline', sentinel: length, component: 'Tile', select: '.a-tile', read: style('padding-inline-start'), expected: length },
  { token: '--tile-gap', sentinel: length, component: 'Tile', select: '.a-tile-value', read: style('column-gap'), expected: length },
  { token: '--tile-gap', sentinel: length, component: 'Tile', select: '.a-tile', read: style('column-gap'), expected: length },
  { token: '--tile-value-font', sentinel: 'italic 600 21px/1 serif', component: 'Tile', select: '.a-tile-value', read: style('font-size'), expected: '21px' },
  { token: '--tile-label-color', sentinel: color, component: 'Tile', select: '.a-tile-label', read: style('color'), expected: color },
  { token: '--tile-detail-color', sentinel: color, component: 'Tile', select: '.a-tile-detail', read: style('color'), expected: color },
  { token: '--tile-bg-hover', sentinel: color, component: 'Tile', select: '.a-tile[data-interactive][data-hovered]', read: style('background-color'), expected: color, setup: hoverFirstLinkedTile },
];

const checkCircle: PropagationCase[] = [
  { token: '--check-circle-size', sentinel: length, component: 'CheckCircle', select: '.a-check-circle', read: style('inline-size'), expected: length },
  { token: '--check-circle-radius', sentinel: length, component: 'CheckCircle', select: '.a-check-circle', read: style('border-top-left-radius'), expected: length },
  { token: '--check-circle-ring', sentinel: color, component: 'CheckCircle', select: '.a-check-circle:not([data-selected])', read: style('box-shadow'), expected: `${color} 0px 0px 0px 1.5px inset` },
  { token: '--check-circle-ring-width', sentinel: length, component: 'CheckCircle', select: '.a-check-circle:not([data-selected])', read: (el) => /(\d+(?:\.\d+)?px)(?: inset)?$/.exec(getComputedStyle(el).boxShadow)?.[1] ?? '', expected: length },
  { token: '--check-circle-hit-inset', sentinel: '-7px', component: 'CheckCircle', select: '.a-check-circle', read: pseudo('inset-block-start', '::after'), expected: '-7px' },
  { token: '--check-circle-glyph-size', sentinel: length, component: 'CheckCircle', select: '.a-check-circle .a-icon', read: style('inline-size'), expected: length },
  { token: '--check-circle-bg-checked', sentinel: color, component: 'CheckCircle', select: '.a-check-circle[data-selected]', read: style('background-color'), expected: color },
  { token: '--check-circle-color-checked', sentinel: color, component: 'CheckCircle', select: '.a-check-circle[data-selected]', read: style('color'), expected: color },
];

const timeline: PropagationCase[] = [
  { token: '--timeline-gap', sentinel: length, component: 'Timeline', select: '.a-timeline-event', read: style('column-gap'), expected: length },
  { token: '--timeline-gap', sentinel: length, component: 'Timeline', select: '.a-timeline-body', read: style('padding-block-start'), expected: length },
  { token: '--timeline-rail-color', sentinel: color, component: 'Timeline', select: '.a-timeline-marker', read: pseudo('border-left-color', '::before'), expected: color },
  { token: '--timeline-rail-width', sentinel: length, component: 'Timeline', select: '.a-timeline-marker', read: pseudo('border-left-width', '::before'), expected: length },
  { token: '--timeline-dot-size', sentinel: length, component: 'Timeline', select: '.a-timeline-marker .a-dot', read: style('inline-size'), expected: length },
  { token: '--timeline-when-color', sentinel: color, component: 'Timeline', select: '.a-timeline-when', read: style('color'), expected: color },
];

const carousel: PropagationCase[] = [
  { token: '--carousel-gap', sentinel: length, component: 'Carousel', select: '.a-carousel-track', read: style('column-gap'), expected: length },
  { token: '--carousel-item-min-inline-size', sentinel: length, component: 'Carousel', select: '.a-carousel-item', read: style('flex-basis'), expected: length },
  { token: '--carousel-padding-inline', sentinel: '77px', component: 'Carousel', select: '.a-carousel-track', read: style('padding-inline-start'), expected: '77px' },
];

const progressBar: PropagationCase[] = [
  { token: '--progress-bar-block-size', sentinel: length, component: 'ProgressBar', select: '.a-progress-bar', read: style('block-size'), expected: length },
  { token: '--progress-bar-track', sentinel: color, component: 'ProgressBar', select: '.a-progress-bar', read: style('background-color'), expected: color },
  { token: '--progress-bar-value', sentinel: color, component: 'ProgressBar', select: '.a-progress-bar:not([data-tone], [data-hue]) > .a-progress-bar-value', read: style('background-color'), expected: color },
  { token: '--progress-bar-radius', sentinel: length, component: 'ProgressBar', select: '.a-progress-bar', read: style('border-top-left-radius'), expected: length },
];

const meter: PropagationCase[] = [
  { token: '--meter-block-size', sentinel: length, component: 'Meter', select: '.a-meter', read: style('block-size'), expected: length },
  { token: '--meter-track', sentinel: color, component: 'Meter', select: '.a-meter', read: style('background-color'), expected: color },
  { token: '--meter-gap', sentinel: length, component: 'Meter', select: '.a-meter', read: style('column-gap'), expected: length },
  { token: '--meter-radius', sentinel: length, component: 'Meter', select: '.a-meter', read: style('border-top-left-radius'), expected: length },
];

const dayStrip: PropagationCase[] = [
  { token: '--day-strip-block-size', sentinel: length, component: 'DayStrip', select: '.a-day-strip-days', read: style('block-size'), expected: length },
  { token: '--day-strip-gap', sentinel: length, component: 'DayStrip', select: '.a-day-strip-days', read: style('column-gap'), expected: length },
  { token: '--day-strip-radius', sentinel: length, component: 'DayStrip', select: '.a-day-strip-day', read: style('border-top-left-radius'), expected: length },
  { token: '--day-strip-success', sentinel: color, component: 'DayStrip', select: '.a-day-strip-day[data-tone="success"]', read: style('background-color'), expected: color },
  { token: '--day-strip-warning', sentinel: color, component: 'DayStrip', select: '.a-day-strip-day[data-tone="warning"]', read: style('background-color'), expected: color },
  { token: '--day-strip-critical', sentinel: color, component: 'DayStrip', select: '.a-day-strip-day[data-tone="critical"]', read: style('background-color'), expected: color },
  { token: '--day-strip-none', sentinel: color, component: 'DayStrip', select: '.a-day-strip-day[data-tone="none"]', read: style('background-color'), expected: color },
  { token: '--day-strip-caption-gap', sentinel: length, component: 'DayStrip', select: '.a-day-strip', read: style('row-gap'), expected: length },
  { token: '--day-strip-caption-font', sentinel: font, component: 'DayStrip', select: '.a-day-strip-captions', read: style('font-size'), expected: '21px' },
  { token: '--day-strip-caption-tracking', sentinel: length, component: 'DayStrip', select: '.a-day-strip-captions', read: style('letter-spacing'), expected: length },
  { token: '--day-strip-caption-color', sentinel: color, component: 'DayStrip', select: '.a-day-strip-captions', read: style('color'), expected: color },
];
const dayStripForced: PropagationCase = { token: '--day-strip-forced-border', sentinel: forcedOutline, component: 'DayStrip', select: '.a-day-strip-day[data-tone="warning"]', read: style('border-top-width'), expected: length, setup: forcedColors };

const lineChart: PropagationCase[] = [
  { token: '--line-chart-block-size', sentinel: length, component: 'LineChart', select: '.a-line-chart-plot', read: style('block-size'), expected: length },
  { token: '--line-chart-gap', sentinel: length, component: 'LineChart', select: '.a-line-chart', read: style('row-gap'), expected: length },
  { token: '--line-chart-line', sentinel: color, component: 'LineChart', select: '.a-line-chart-line', read: style('stroke'), expected: color },
  { token: '--line-chart-stroke', sentinel: length, component: 'LineChart', select: '.a-line-chart-line', read: style('stroke-width'), expected: length },
  { token: '--line-chart-area-opacity', sentinel: '0.7', component: 'LineChart', select: '.a-line-chart-area', read: style('fill-opacity'), expected: '0.7' },
  { token: '--line-chart-grid', sentinel: color, component: 'LineChart', select: '.a-line-chart-grid', read: style('stroke'), expected: color },
  { token: '--line-chart-grid-stroke', sentinel: length, component: 'LineChart', select: '.a-line-chart-grid', read: style('stroke-width'), expected: length },
  { token: '--line-chart-threshold', sentinel: color, component: 'LineChart', select: '.a-line-chart-threshold', read: style('stroke'), expected: color },
  { token: '--line-chart-threshold-dash', sentinel: '7 7', component: 'LineChart', select: '.a-line-chart-threshold', read: style('stroke-dasharray'), expected: '7px, 7px' },
  { token: '--line-chart-threshold-label-color', sentinel: color, component: 'LineChart', select: '.a-line-chart-threshold-label', read: style('color'), expected: color },
  { token: '--line-chart-range', sentinel: color, component: 'LineChart', select: '.a-line-chart-range', read: style('background-color'), expected: color },
  // The second sample outage lasts two minutes of a day, far under the sentinel width
  { token: '--line-chart-range-min-size', sentinel: length, component: 'LineChart', select: '.a-line-chart-range:nth-child(2 of .a-line-chart-range)', read: style('inline-size'), expected: length },
  { token: '--line-chart-crosshair', sentinel: color, component: 'LineChart', select: '.a-line-chart-crosshair', read: style('border-left-color'), expected: color },
  { token: '--line-chart-dot-size', sentinel: length, component: 'LineChart', select: '.a-line-chart-dot', read: style('inline-size'), expected: length },
  { token: '--line-chart-dot-ring', sentinel: forcedOutline, component: 'LineChart', select: '.a-line-chart-dot', read: style('border-top-width'), expected: length },
  { token: '--line-chart-fade', sentinel: '777ms', component: 'LineChart', select: '.a-line-chart-crosshair', read: style('transition-duration'), expected: '0.777s' },
  { token: '--line-chart-readout-font', sentinel: font, component: 'LineChart', select: '.a-line-chart-readout', read: style('font-size'), expected: '21px' },
  { token: '--line-chart-readout-color', sentinel: color, component: 'LineChart', select: '.a-line-chart-readout', read: style('color'), expected: color },
  { token: '--line-chart-caption-font', sentinel: font, component: 'LineChart', select: '.a-line-chart-captions, .a-line-chart-threshold-label', read: style('font-size'), expected: '21px' },
  { token: '--line-chart-caption-tracking', sentinel: length, component: 'LineChart', select: '.a-line-chart-captions, .a-line-chart-readout', read: style('letter-spacing'), expected: length },
  { token: '--line-chart-caption-color', sentinel: color, component: 'LineChart', select: '.a-line-chart-captions', read: style('color'), expected: color },
];

/** Gives every bar with a value a zero share, so each one shows the smallest size. */
const flattenBars = async () => {
  for (const bar of document.querySelectorAll<HTMLElement>('[data-gallery-render] .a-bar-chart-bar:not([data-tone="none"])')) bar.style.setProperty('--_value', '0');
};

/** Hovers the first bar and stops the fade, so the others read their resting opacity at once. */
const hoverFirstBar = async () => {
  for (const fill of document.querySelectorAll<HTMLElement>('[data-gallery-render] .a-bar-chart-fill')) fill.style.transition = 'none';
  await userEvent.hover(document.querySelector('[data-gallery-render] .a-bar-chart-bar')!);
};

const barChart: PropagationCase[] = [
  { token: '--bar-chart-block-size', sentinel: length, component: 'BarChart', select: '.a-bar-chart-bars', read: style('block-size'), expected: length },
  { token: '--bar-chart-gap', sentinel: length, component: 'BarChart', select: '.a-bar-chart-bars', read: style('column-gap'), expected: length },
  { token: '--bar-chart-radius', sentinel: length, component: 'BarChart', select: '.a-bar-chart-fill', read: style('border-top-left-radius'), expected: length },
  { token: '--bar-chart-bar', sentinel: color, component: 'BarChart', select: '.a-bar-chart-bar:not([data-tone]) .a-bar-chart-fill', read: style('background-color'), expected: color },
  { token: '--bar-chart-critical', sentinel: color, component: 'BarChart', select: '.a-bar-chart-bar[data-tone="critical"] .a-bar-chart-fill', read: style('background-color'), expected: color },
  { token: '--bar-chart-none', sentinel: color, component: 'BarChart', select: '.a-bar-chart-bar[data-tone="none"] .a-bar-chart-fill', read: style('background-color'), expected: color },
  { token: '--bar-chart-none-size', sentinel: length, component: 'BarChart', select: '.a-bar-chart-bar[data-tone="none"] .a-bar-chart-fill', read: style('block-size'), expected: length },
  { token: '--bar-chart-min-size', sentinel: length, component: 'BarChart', select: '.a-bar-chart-bar:not([data-tone="none"]) .a-bar-chart-fill', read: style('block-size'), expected: length, setup: flattenBars },
  { token: '--bar-chart-rest-opacity', sentinel: '0.7', component: 'BarChart', select: '.a-bar-chart-bar:not([data-active]) .a-bar-chart-fill', read: style('opacity'), expected: '0.7', setup: hoverFirstBar },
  { token: '--bar-chart-fade', sentinel: '777ms', component: 'BarChart', select: '.a-bar-chart-fill', read: style('transition-duration'), expected: '0.777s' },
  { token: '--bar-chart-caption-gap', sentinel: length, component: 'BarChart', select: '.a-bar-chart', read: style('row-gap'), expected: length },
  { token: '--bar-chart-readout-font', sentinel: font, component: 'BarChart', select: '.a-bar-chart-readout', read: style('font-size'), expected: '21px' },
  { token: '--bar-chart-readout-color', sentinel: color, component: 'BarChart', select: '.a-bar-chart-readout', read: style('color'), expected: color },
  { token: '--bar-chart-caption-font', sentinel: font, component: 'BarChart', select: '.a-bar-chart-captions', read: style('font-size'), expected: '21px' },
  { token: '--bar-chart-caption-tracking', sentinel: length, component: 'BarChart', select: '.a-bar-chart-captions, .a-bar-chart-readout', read: style('letter-spacing'), expected: length },
  { token: '--bar-chart-caption-color', sentinel: color, component: 'BarChart', select: '.a-bar-chart-captions', read: style('color'), expected: color },
];

const sparkline: PropagationCase[] = [
  { token: '--sparkline-inline-size', sentinel: length, component: 'Sparkline', select: '.a-sparkline', read: style('inline-size'), expected: length },
  { token: '--sparkline-block-size', sentinel: length, component: 'Sparkline', select: '.a-sparkline', read: style('block-size'), expected: length },
  { token: '--sparkline-stroke', sentinel: length, component: 'Sparkline', select: '.a-sparkline-line', read: style('stroke-width'), expected: length },
  { token: '--sparkline-line', sentinel: color, component: 'Sparkline', select: '.a-sparkline:not([data-tone]) .a-sparkline-line', read: style('stroke'), expected: color },
];

/** Waits for Leaflet, which loads in an effect, to draw the gallery's markers. */
const mapReady = async () => {
  for (let i = 0; i < 100; i++) {
    if (document.querySelector('[data-gallery-render] .a-map-marker[data-pulse]') && document.querySelector('[data-gallery-render] .a-map-zoom')) return;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw new Error('the map never drew its markers');
};
const mapDark = async () => {
  await mapReady();
  const meta = document.createElement('meta');
  meta.name = 'color-scheme';
  meta.content = 'dark';
  document.head.append(meta);
};
const big = '777px';
const filter = 'blur(7px)';
const ring = '.a-map-marker[data-pulse]';

const map: PropagationCase[] = [
  { token: '--map-block-size', sentinel: big, component: 'Map', select: '.a-map[data-size="regular"]', read: style('block-size'), expected: big },
  { token: '--map-min-block-size', sentinel: big, component: 'Map', select: '.a-map[data-size="regular"]', read: style('block-size'), expected: big },
  { token: '--map-block-size-tall', sentinel: big, component: 'Map', select: '.a-map[data-size="tall"]', read: style('block-size'), expected: big },
  { token: '--map-min-block-size-tall', sentinel: big, component: 'Map', select: '.a-map[data-size="tall"]', read: style('block-size'), expected: big },
  { token: '--map-radius', sentinel: length, component: 'Map', select: '.a-map-canvas', read: style('border-top-left-radius'), expected: length },
  { token: '--map-background', sentinel: color, component: 'Map', select: '.a-map-canvas', read: style('background-color'), expected: color },
  { token: '--map-tile-filter', sentinel: filter, component: 'Map', select: '.a-map-tiles', read: style('filter'), expected: filter, setup: mapReady },
  { token: '--map-tile-filter-dark', sentinel: filter, component: 'Map', select: '.a-map-tiles', read: style('filter'), expected: filter, setup: mapDark },
  { token: '--map-dot-size', sentinel: length, component: 'Map', select: '.a-map-dot', read: style('inline-size'), expected: length, setup: mapReady },
  { token: '--map-arrow-size', sentinel: length, component: 'Map', select: '.a-map-arrow', read: style('inline-size'), expected: length, setup: mapReady },
  { token: '--map-marker-ring-width', sentinel: length, component: 'Map', select: '.a-map-dot', read: style('border-top-width'), expected: length, setup: mapReady },
  { token: '--map-marker-ring-color', sentinel: color, component: 'Map', select: '.a-map-dot', read: style('border-top-color'), expected: color, setup: mapReady },
  { token: '--map-marker-shadow', sentinel: filter, component: 'Map', select: '.a-map-dot', read: style('filter'), expected: filter, setup: mapReady },
  { token: '--map-pulse-scale', sentinel: '7', component: 'Map', select: ring, read: pseudo('--_pulse-to', '::before'), expected: '7', setup: mapReady },
  { token: '--map-pulse-opacity', sentinel: '0.07', component: 'Map', select: ring, read: pseudo('--_pulse-from', '::before'), expected: '0.07', setup: mapReady },
  { token: '--map-pulse-duration', sentinel: '7s', component: 'Map', select: ring, read: pseudo('animation-duration', '::before'), expected: '7s', setup: mapReady },
  { token: '--map-pulse-iterations', sentinel: '7', component: 'Map', select: ring, read: pseudo('animation-iteration-count', '::before'), expected: '7', setup: mapReady },
  { token: '--map-trail', sentinel: color, component: 'Map', select: '.a-map-trail', read: style('stroke'), expected: color, setup: mapReady },
  { token: '--map-trail-stroke', sentinel: length, component: 'Map', select: '.a-map-trail', read: style('stroke-width'), expected: length, setup: mapReady },
  { token: '--map-trail-dash', sentinel: length, component: 'Map', select: '.a-map-trail', read: style('stroke-dasharray'), expected: length, setup: mapReady },
  { token: '--map-overlay-background', sentinel: color, component: 'Map', select: '.a-map-message', read: style('background-color'), expected: color },
  { token: '--map-overlay-color', sentinel: color, component: 'Map', select: '.a-map-message', read: style('color'), expected: color },
  { token: '--map-overlay-secondary-color', sentinel: color, component: 'Map', select: '.a-map-attribution', read: style('color'), expected: color },
  { token: '--map-overlay-font', sentinel: font, component: 'Map', select: '.a-map-message', read: style('font-size'), expected: '21px' },
  { token: '--map-overlay-padding', sentinel: length, component: 'Map', select: '.a-map-message', read: style('padding-top'), expected: length },
  { token: '--map-overlay-radius', sentinel: length, component: 'Map', select: '.a-map-message', read: style('border-top-left-radius'), expected: length },
  { token: '--map-overlay-shadow', sentinel: shadow, component: 'Map', select: '.a-map-message', read: style('box-shadow'), expected: shadowComputed },
  { token: '--map-control-size', sentinel: length, component: 'Map', select: '.a-map-zoom > a', read: style('inline-size'), expected: length, setup: mapReady },
  { token: '--map-attribution-font', sentinel: font, component: 'Map', select: '.a-map-attribution', read: style('font-size'), expected: '21px' },
];

const progressRing: PropagationCase[] = [
  { token: '--progress-ring-size', sentinel: length, component: 'ProgressRing', select: '.a-progress-ring-svg', read: style('inline-size'), expected: length, setup: regularViewport },
  { token: '--progress-ring-size-compact', sentinel: length, component: 'ProgressRing', select: '.a-progress-ring-svg', read: style('inline-size'), expected: length, setup: compactViewport },
  { token: '--progress-ring-stroke', sentinel: '3', component: 'ProgressRing', select: '.a-progress-ring-value', read: style('stroke-width'), expected: '3px' },
  { token: '--progress-ring-track', sentinel: color, component: 'ProgressRing', select: '.a-progress-ring-track', read: style('stroke'), expected: color },
  { token: '--progress-ring-value', sentinel: color, component: 'ProgressRing', select: '.a-progress-ring:not([data-tone], [data-hue]) .a-progress-ring-value', read: style('stroke'), expected: color },
  { token: '--progress-ring-caption-color', sentinel: color, component: 'ProgressRing', select: '.a-progress-ring-caption', read: style('color'), expected: color },
];

const statusLabel: PropagationCase[] = [
  { token: '--status-label-gap', sentinel: length, component: 'StatusLabel', select: '.a-status-label', read: style('column-gap'), expected: length },
];

const textInput = '.a-text-field-input';
const textFieldError = '.a-text-field-error';
const textFieldDescription = '.a-text-field-description';
const invalidInput = '.a-text-field[data-invalid] .a-text-field-input';
const validInput = '.a-text-field:not([data-invalid]) .a-text-field-input';

const textField: PropagationCase[] = [
  { token: '--text-field-gap', sentinel: length, component: 'TextField', select: '.a-text-field', read: style('row-gap'), expected: length },
  { token: '--text-field-label-font', sentinel: font, component: 'TextField', select: '.a-text-field-label', read: style('font-size'), expected: '21px' },
  { token: '--text-field-label-tracking', sentinel: length, component: 'TextField', select: '.a-text-field-label', read: style('letter-spacing'), expected: length },
  { token: '--text-field-label-color', sentinel: color, component: 'TextField', select: '.a-text-field-label', read: style('color'), expected: color },
  { token: '--text-field-min-block-size', sentinel: '70px', component: 'TextField', select: textInput, read: style('min-height'), expected: '70px' },
  { token: '--text-field-padding-inline', sentinel: length, component: 'TextField', select: textInput, read: style('padding-left'), expected: length },
  radius('--text-field-radius', 'TextField', textInput),
  { token: '--text-field-border-width', sentinel: length, component: 'TextField', select: textInput, read: style('border-left-width'), expected: length },
  { token: '--text-field-border', sentinel: color, component: 'TextField', select: validInput, read: style('border-left-color'), expected: color, unchanged: invalidInput },
  { token: '--text-field-border-invalid', sentinel: color, component: 'TextField', select: invalidInput, read: style('border-left-color'), expected: color, unchanged: validInput },
  { token: '--text-field-bg', sentinel: color, component: 'TextField', select: textInput, read: style('background-color'), expected: color },
  { token: '--text-field-color', sentinel: color, component: 'TextField', select: textInput, read: style('color'), expected: color },
  { token: '--text-field-font', sentinel: font, component: 'TextField', select: textInput, read: style('font-size'), expected: '21px' },
  { token: '--text-field-tracking', sentinel: length, component: 'TextField', select: textInput, read: style('letter-spacing'), expected: length },
  { token: '--text-field-placeholder-color', sentinel: color, component: 'TextField', select: `${textInput}[placeholder]`, read: (el) => getComputedStyle(el, '::placeholder').getPropertyValue('color'), expected: color },
  { token: '--text-field-help-font', sentinel: font, component: 'TextField', select: `${textFieldDescription}, ${textFieldError}`, read: style('font-size'), expected: '21px' },
  { token: '--text-field-help-tracking', sentinel: length, component: 'TextField', select: `${textFieldDescription}, ${textFieldError}`, read: style('letter-spacing'), expected: length },
  { token: '--text-field-description-color', sentinel: color, component: 'TextField', select: textFieldDescription, read: style('color'), expected: color },
  { token: '--text-field-error-color', sentinel: color, component: 'TextField', select: textFieldError, read: style('color'), expected: color },
  { token: '--text-field-disabled-opacity', sentinel: '0.7', component: 'TextField', select: '.a-text-field[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-text-field:not([data-disabled])' },
];

/** Hovers the first rendered match and waits for React Aria to mark it. */
const hoverFirst = (selector: string, before?: () => Promise<void>) => async () => {
  await before?.();
  const el = document.querySelector(`[data-gallery-render] ${selector}`);
  if (!el) throw new Error(`no ${selector} to hover`);
  await userEvent.hover(el);
  for (let i = 0; i < 50; i++) {
    if (el.hasAttribute('data-hovered')) return;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw new Error(`${selector} never reported hover`);
};

const dtf = '.a-date-time-field';
const dtfGroup = `${dtf}-group`;
const dtfSegment = `${dtf}-segment:not([data-type="literal"])`;
const dtfButton = `${dtf}-button`;
const dtfHelp = `${dtf}-description, ${dtf}-error`;
const dtfCell = `${dtf}-calendar-cell`;
const dtfPlainCell = `${dtfCell}:not([data-today], [data-selected])`;
const dtfSelectedCell = `${dtfCell}[data-selected]`;

/** The gallery's open calendar holds focus and covers the page, so a focus or hover case closes it first. */
const closeCalendar = async () => {
  if (!document.querySelector('[data-gallery-render] .a-date-time-field-popover')) return;
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => {
    if (document.querySelector('[data-gallery-render] .a-date-time-field-popover')) throw new Error('the calendar never closed');
  });
};

/** Focuses the first segment of the first field, which React Aria then marks. */
const focusFirstSegment = async () => {
  await closeCalendar();
  const segment = document.querySelector<HTMLElement>(`[data-gallery-render] ${dtfSegment}`);
  if (!segment) throw new Error('no segment to focus');
  segment.focus();
  await vi.waitFor(() => {
    if (!segment.hasAttribute('data-focused')) throw new Error('the segment never reported focus');
  });
};

const mg = '.a-month-grid';
const mgCell = `${mg}-cell`;
const mgInside = `${mgCell}:not([data-outside-month])`;
const mgPlainDay = `${mgInside}:not([data-current], [data-selected]) ${mg}-day`;
const mgSelectedDay = `${mgCell}[data-selected] ${mg}-day`;
const mgTodayDay = `${mgInside}[data-current]:not([data-selected]) ${mg}-day`;

/** Tabs until a day of the month grid holds keyboard focus, which React Aria marks focus-visible. */
const focusMonthGridDay = async () => {
  for (let i = 0; i < 20 && !document.querySelector(`[data-gallery-render] ${mgCell}[data-focus-visible]`); i++) await userEvent.keyboard('{Tab}');
  if (!document.querySelector(`[data-gallery-render] ${mgCell}[data-focus-visible]`)) throw new Error('no day took keyboard focus');
};

/** Turns every gallery render right to left, where the month grid mirrors its arrows. */
const rightToLeft = async () => {
  for (const el of document.querySelectorAll('[data-gallery-render]')) el.setAttribute('dir', 'rtl');
};

const monthGrid: PropagationCase[] = [
  { token: '--month-grid-arrow-rtl-scale', sentinel: '2 3', component: 'MonthGrid', select: `${mg}-header .a-icon`, read: style('scale'), expected: '2 3', setup: rightToLeft },
  { token: '--month-grid-gap', sentinel: length, component: 'MonthGrid', select: mg, read: style('row-gap'), expected: length },
  { token: '--month-grid-header-gap', sentinel: length, component: 'MonthGrid', select: `${mg}-header`, read: style('column-gap'), expected: length },
  { token: '--month-grid-heading-font', sentinel: font, component: 'MonthGrid', select: `${mg}-heading`, read: style('font-size'), expected: '21px' },
  { token: '--month-grid-heading-tracking', sentinel: length, component: 'MonthGrid', select: `${mg}-heading`, read: style('letter-spacing'), expected: length },
  { token: '--month-grid-heading-color', sentinel: color, component: 'MonthGrid', select: `${mg}-heading`, read: style('color'), expected: color },
  { token: '--month-grid-weekday-font', sentinel: font, component: 'MonthGrid', select: `${mg}-weekday`, read: style('font-size'), expected: '21px' },
  { token: '--month-grid-weekday-tracking', sentinel: length, component: 'MonthGrid', select: `${mg}-weekday`, read: style('letter-spacing'), expected: length },
  { token: '--month-grid-weekday-color', sentinel: color, component: 'MonthGrid', select: `${mg}-weekday`, read: style('color'), expected: color },
  { token: '--month-grid-weekday-padding-block', sentinel: length, component: 'MonthGrid', select: `${mg}-weekday`, read: style('padding-top'), expected: length },
  { token: '--month-grid-cell-block-size', sentinel: '90px', component: 'MonthGrid', select: mgCell, read: style('min-height'), expected: '90px' },
  { token: '--month-grid-cell-padding-block', sentinel: length, component: 'MonthGrid', select: mgCell, read: style('padding-top'), expected: length },
  { token: '--month-grid-cell-gap', sentinel: length, component: 'MonthGrid', select: mgCell, read: style('row-gap'), expected: length },
  radius('--month-grid-cell-radius', 'MonthGrid', mgCell),
  { token: '--month-grid-cell-bg-hover', sentinel: color, component: 'MonthGrid', select: `${mgCell}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverFirst(mgInside) },
  { token: '--month-grid-focus-offset', sentinel: length, component: 'MonthGrid', select: `${mgCell}[data-focus-visible]`, read: style('outline-offset'), expected: length, setup: focusMonthGridDay },
  { token: '--month-grid-day-size', sentinel: '70px', component: 'MonthGrid', select: `${mg}-day`, read: style('height'), expected: '70px' },
  radius('--month-grid-day-radius', 'MonthGrid', `${mg}-day, ${mg}-mark`),
  { token: '--month-grid-day-font', sentinel: font, component: 'MonthGrid', select: `${mg}-day`, read: style('font-size'), expected: '21px' },
  { token: '--month-grid-day-tracking', sentinel: length, component: 'MonthGrid', select: `${mg}-day`, read: style('letter-spacing'), expected: length },
  { token: '--month-grid-day-color', sentinel: color, component: 'MonthGrid', select: mgPlainDay, read: style('color'), expected: color, unchanged: mgSelectedDay },
  { token: '--month-grid-day-color-outside', sentinel: color, component: 'MonthGrid', select: `${mgCell}[data-outside-month] ${mg}-day`, read: style('color'), expected: color, unchanged: mgPlainDay },
  { token: '--month-grid-today-color', sentinel: color, component: 'MonthGrid', select: mgTodayDay, read: style('color'), expected: color, unchanged: mgPlainDay },
  { token: '--month-grid-today-ring-width', sentinel: length, component: 'MonthGrid', select: mgTodayDay, read: style('outline-width'), expected: length },
  { token: '--month-grid-today-ring-color', sentinel: color, component: 'MonthGrid', select: mgTodayDay, read: style('outline-color'), expected: color },
  { token: '--month-grid-selected-bg', sentinel: color, component: 'MonthGrid', select: mgSelectedDay, read: style('background-color'), expected: color, unchanged: mgPlainDay },
  { token: '--month-grid-selected-color', sentinel: color, component: 'MonthGrid', select: mgSelectedDay, read: style('color'), expected: color, unchanged: mgPlainDay },
  { token: '--month-grid-mark-size', sentinel: length, component: 'MonthGrid', select: `${mg}-mark`, read: style('width'), expected: length },
  { token: '--month-grid-mark-gap', sentinel: length, component: 'MonthGrid', select: `${mg}-marks`, read: style('column-gap'), expected: length },
  ...(['neutral', 'info', 'success', 'warning', 'critical'] as const).map(
    (tone): PropagationCase => ({ token: `--month-grid-mark-${tone}`, sentinel: color, component: 'MonthGrid', select: `${mg}-mark[data-tone="${tone}"]`, read: style('background-color'), expected: color }),
  ),
];
const monthGridForced: PropagationCase = { token: '--month-grid-forced-ring', sentinel: forcedOutline, component: 'MonthGrid', select: `${mgCell}[data-current] ${mg}-day`, read: style('outline-width'), expected: length, setup: forcedColors };

const dateTimeField: PropagationCase[] = [
  { token: '--date-time-field-gap', sentinel: length, component: 'DateTimeField', select: dtf, read: style('row-gap'), expected: length },
  { token: '--date-time-field-label-font', sentinel: font, component: 'DateTimeField', select: `${dtf}-label`, read: style('font-size'), expected: '21px' },
  { token: '--date-time-field-label-tracking', sentinel: length, component: 'DateTimeField', select: `${dtf}-label`, read: style('letter-spacing'), expected: length },
  { token: '--date-time-field-label-color', sentinel: color, component: 'DateTimeField', select: `${dtf}-label`, read: style('color'), expected: color },
  { token: '--date-time-field-min-block-size', sentinel: '70px', component: 'DateTimeField', select: dtfGroup, read: style('min-height'), expected: '70px' },
  { token: '--date-time-field-padding-inline', sentinel: length, component: 'DateTimeField', select: dtfGroup, read: style('padding-left'), expected: length },
  radius('--date-time-field-radius', 'DateTimeField', dtfGroup),
  { token: '--date-time-field-border-width', sentinel: length, component: 'DateTimeField', select: dtfGroup, read: style('border-left-width'), expected: length },
  { token: '--date-time-field-border', sentinel: color, component: 'DateTimeField', select: `${dtf}:not([data-invalid]) ${dtfGroup}`, read: style('border-left-color'), expected: color, unchanged: `${dtf}[data-invalid] ${dtfGroup}` },
  { token: '--date-time-field-border-invalid', sentinel: color, component: 'DateTimeField', select: `${dtf}[data-invalid] ${dtfGroup}`, read: style('border-left-color'), expected: color, unchanged: `${dtf}:not([data-invalid]) ${dtfGroup}` },
  { token: '--date-time-field-bg', sentinel: color, component: 'DateTimeField', select: dtfGroup, read: style('background-color'), expected: color },
  { token: '--date-time-field-color', sentinel: color, component: 'DateTimeField', select: `${dtfSegment}:not([data-placeholder])`, read: style('color'), expected: color },
  { token: '--date-time-field-font', sentinel: font, component: 'DateTimeField', select: dtfSegment, read: style('font-size'), expected: '21px' },
  { token: '--date-time-field-tracking', sentinel: length, component: 'DateTimeField', select: dtfSegment, read: style('letter-spacing'), expected: length },
  { token: '--date-time-field-placeholder-color', sentinel: color, component: 'DateTimeField', select: `${dtfSegment}[data-placeholder]`, read: style('color'), expected: color, unchanged: `${dtfSegment}:not([data-placeholder])` },
  { token: '--date-time-field-segment-padding-inline', sentinel: length, component: 'DateTimeField', select: dtfSegment, read: style('padding-left'), expected: length },
  radius('--date-time-field-segment-radius', 'DateTimeField', dtfSegment),
  { token: '--date-time-field-segment-bg-focus', sentinel: color, component: 'DateTimeField', select: `${dtfSegment}[data-focused]`, read: style('background-color'), expected: color, setup: focusFirstSegment },
  { token: '--date-time-field-segment-color-focus', sentinel: color, component: 'DateTimeField', select: `${dtfSegment}[data-focused]`, read: style('color'), expected: color, setup: focusFirstSegment },
  { token: '--date-time-field-button-inline-size', sentinel: '70px', component: 'DateTimeField', select: dtfButton, read: style('width'), expected: '70px' },
  { token: '--date-time-field-button-outset', sentinel: length, component: 'DateTimeField', select: dtfButton, read: style('margin-top'), expected: length },
  { token: '--date-time-field-button-icon-size', sentinel: length, component: 'DateTimeField', select: `${dtfButton} .a-icon, ${dtf}-calendar-nav .a-icon`, read: style('width'), expected: length },
  { token: '--date-time-field-button-color', sentinel: color, component: 'DateTimeField', select: dtfButton, read: style('color'), expected: color },
  { token: '--date-time-field-button-bg-hover', sentinel: color, component: 'DateTimeField', select: `${dtfButton}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverFirst(dtfButton, closeCalendar) },
  { token: '--date-time-field-help-font', sentinel: font, component: 'DateTimeField', select: dtfHelp, read: style('font-size'), expected: '21px' },
  { token: '--date-time-field-help-tracking', sentinel: length, component: 'DateTimeField', select: dtfHelp, read: style('letter-spacing'), expected: length },
  { token: '--date-time-field-description-color', sentinel: color, component: 'DateTimeField', select: `${dtf}-description`, read: style('color'), expected: color },
  { token: '--date-time-field-error-color', sentinel: color, component: 'DateTimeField', select: `${dtf}-error`, read: style('color'), expected: color },
  { token: '--date-time-field-disabled-opacity', sentinel: '0.7', component: 'DateTimeField', select: `${dtf}[data-disabled]`, read: style('opacity'), expected: '0.7', unchanged: `${dtf}:not([data-disabled])` },
  radius('--date-time-field-popover-radius', 'DateTimeField', `${dtf}-popover`),
  { token: '--date-time-field-popover-padding', sentinel: length, component: 'DateTimeField', select: `${dtf}-popover`, read: style('padding-top'), expected: length },
  { token: '--date-time-field-calendar-gap', sentinel: length, component: 'DateTimeField', select: `${dtf}-calendar, ${dtf}-calendar-header`, read: style('row-gap'), expected: length },
  { token: '--date-time-field-calendar-heading-font', sentinel: font, component: 'DateTimeField', select: `${dtf}-calendar-heading`, read: style('font-size'), expected: '21px' },
  { token: '--date-time-field-calendar-heading-tracking', sentinel: length, component: 'DateTimeField', select: `${dtf}-calendar-heading`, read: style('letter-spacing'), expected: length },
  { token: '--date-time-field-calendar-heading-color', sentinel: color, component: 'DateTimeField', select: `${dtf}-calendar-heading`, read: style('color'), expected: color },
  { token: '--date-time-field-calendar-nav-size', sentinel: '70px', component: 'DateTimeField', select: `${dtf}-calendar-nav`, read: style('height'), expected: '70px' },
  { token: '--date-time-field-calendar-nav-color', sentinel: color, component: 'DateTimeField', select: `${dtf}-calendar-nav`, read: style('color'), expected: color },
  { token: '--date-time-field-calendar-previous-rotate', sentinel: '90deg', component: 'DateTimeField', select: `${dtf}-calendar-nav[slot="previous"] .a-icon`, read: style('rotate'), expected: '90deg', unchanged: `${dtf}-calendar-nav[slot="next"] .a-icon` },
  { token: '--date-time-field-calendar-weekday-font', sentinel: font, component: 'DateTimeField', select: `${dtf}-calendar-weekday`, read: style('font-size'), expected: '21px' },
  { token: '--date-time-field-calendar-weekday-tracking', sentinel: length, component: 'DateTimeField', select: `${dtf}-calendar-weekday`, read: style('letter-spacing'), expected: length },
  { token: '--date-time-field-calendar-weekday-color', sentinel: color, component: 'DateTimeField', select: `${dtf}-calendar-weekday`, read: style('color'), expected: color },
  { token: '--date-time-field-calendar-cell-size', sentinel: '70px', component: 'DateTimeField', select: dtfCell, read: style('height'), expected: '70px' },
  radius('--date-time-field-calendar-cell-radius', 'DateTimeField', `${dtfCell}, ${dtf}-calendar-nav`),
  { token: '--date-time-field-calendar-cell-font', sentinel: font, component: 'DateTimeField', select: dtfCell, read: style('font-size'), expected: '21px' },
  { token: '--date-time-field-calendar-cell-tracking', sentinel: length, component: 'DateTimeField', select: dtfCell, read: style('letter-spacing'), expected: length },
  { token: '--date-time-field-calendar-cell-color', sentinel: color, component: 'DateTimeField', select: dtfPlainCell, read: style('color'), expected: color, unchanged: dtfSelectedCell },
  { token: '--date-time-field-calendar-cell-bg-hover', sentinel: color, component: 'DateTimeField', select: `${dtfCell}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverFirst(`${dtfPlainCell}:not([data-disabled])`) },
  { token: '--date-time-field-calendar-cell-color-today', sentinel: color, component: 'DateTimeField', select: `${dtfCell}[data-today]`, read: style('color'), expected: color, unchanged: dtfPlainCell },
  { token: '--date-time-field-calendar-cell-bg-selected', sentinel: color, component: 'DateTimeField', select: dtfSelectedCell, read: style('background-color'), expected: color },
  { token: '--date-time-field-calendar-cell-color-selected', sentinel: color, component: 'DateTimeField', select: dtfSelectedCell, read: style('color'), expected: color, unchanged: dtfPlainCell },
  { token: '--date-time-field-calendar-cell-disabled-opacity', sentinel: '0.7', component: 'DateTimeField', select: `${dtfCell}[data-disabled]:not([data-outside-month])`, read: style('opacity'), expected: '0.7', unchanged: `${dtfCell}:not([data-disabled])` },
  { token: '--date-time-field-preview-block-size', sentinel: '777px', component: 'DateTimeField', select: `${dtf}-preview`, read: style('min-height'), expected: '777px' },
];

const checkboxBox = '.a-checkbox-box';
const filledBox = '.a-checkbox:is([data-selected], [data-indeterminate]) .a-checkbox-box';
const emptyBox = '.a-checkbox:not([data-selected], [data-indeterminate]) .a-checkbox-box';
const invalidBox = '.a-checkbox[data-invalid] .a-checkbox-box';
const plainBox = '.a-checkbox:not([data-selected], [data-indeterminate], [data-invalid]) .a-checkbox-box';

const checkbox: PropagationCase[] = [
  { token: '--checkbox-size', sentinel: length, component: 'Checkbox', select: checkboxBox, read: style('width'), expected: length },
  radius('--checkbox-radius', 'Checkbox', checkboxBox),
  { token: '--checkbox-border-width', sentinel: length, component: 'Checkbox', select: checkboxBox, read: style('border-left-width'), expected: length },
  { token: '--checkbox-border', sentinel: color, component: 'Checkbox', select: plainBox, read: style('border-left-color'), expected: color, unchanged: filledBox },
  { token: '--checkbox-border-invalid', sentinel: color, component: 'Checkbox', select: invalidBox, read: style('border-left-color'), expected: color, unchanged: plainBox },
  { token: '--checkbox-bg', sentinel: color, component: 'Checkbox', select: emptyBox, read: style('background-color'), expected: color, unchanged: filledBox },
  { token: '--checkbox-bg-checked', sentinel: color, component: 'Checkbox', select: filledBox, read: style('background-color'), expected: color, unchanged: emptyBox },
  { token: '--checkbox-color-checked', sentinel: color, component: 'Checkbox', select: filledBox, read: style('color'), expected: color },
  { token: '--checkbox-glyph-size', sentinel: length, component: 'Checkbox', select: `${checkboxBox} .a-icon`, read: style('width'), expected: length },
  { token: '--checkbox-gap', sentinel: length, component: 'Checkbox', select: '.a-checkbox-button', read: style('column-gap'), expected: length },
  { token: '--checkbox-min-block-size', sentinel: '70px', component: 'Checkbox', select: '.a-checkbox-button', read: style('min-height'), expected: '70px' },
  { token: '--checkbox-font', sentinel: font, component: 'Checkbox', select: '.a-checkbox-label', read: style('font-size'), expected: '21px' },
  { token: '--checkbox-tracking', sentinel: length, component: 'Checkbox', select: '.a-checkbox-label', read: style('letter-spacing'), expected: length },
  { token: '--checkbox-color', sentinel: color, component: 'Checkbox', select: '.a-checkbox-label', read: style('color'), expected: color },
  { token: '--checkbox-error-font', sentinel: font, component: 'Checkbox', select: '.a-checkbox-error', read: style('font-size'), expected: '21px' },
  { token: '--checkbox-error-tracking', sentinel: length, component: 'Checkbox', select: '.a-checkbox-error', read: style('letter-spacing'), expected: length },
  { token: '--checkbox-error-color', sentinel: color, component: 'Checkbox', select: '.a-checkbox-error', read: style('color'), expected: color },
  { token: '--checkbox-disabled-opacity', sentinel: '0.7', component: 'Checkbox', select: '.a-checkbox[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-checkbox:not([data-disabled])' },
];

const standaloneGroup = '.a-form-section-body:not(.a-surface .a-form-section-body)';
const nestedGroup = '.a-surface .a-form-section-body';

const form: PropagationCase[] = [
  { token: '--form-gap', sentinel: length, component: 'Form', select: '.a-form', read: style('row-gap'), expected: length },
  { token: '--form-section-gap', sentinel: length, component: 'Form', select: '.a-form-section', read: style('row-gap'), expected: length },
  { token: '--form-section-padding-inline', sentinel: length, component: 'Form', select: '.a-form-section-title, .a-form-section-footer', read: style('padding-left'), expected: length },
  { token: '--form-section-title-font', sentinel: font, component: 'Form', select: '.a-form-section-title', read: style('font-size'), expected: '21px' },
  { token: '--form-section-title-tracking', sentinel: length, component: 'Form', select: '.a-form-section-title', read: style('letter-spacing'), expected: length },
  { token: '--form-section-title-color', sentinel: color, component: 'Form', select: '.a-form-section-title', read: style('color'), expected: color },
  { token: '--form-section-footer-font', sentinel: font, component: 'Form', select: '.a-form-section-footer', read: style('font-size'), expected: '21px' },
  { token: '--form-section-footer-tracking', sentinel: length, component: 'Form', select: '.a-form-section-footer', read: style('letter-spacing'), expected: length },
  { token: '--form-section-footer-color', sentinel: color, component: 'Form', select: '.a-form-section-footer', read: style('color'), expected: color },
  { token: '--form-section-bg-standalone', sentinel: color, component: 'Form', select: standaloneGroup, read: style('background-color'), expected: color, unchanged: nestedGroup },
  { token: '--form-section-shadow-standalone', sentinel: shadow, component: 'Form', select: standaloneGroup, read: style('box-shadow'), expected: shadowComputed, unchanged: nestedGroup },
  { token: '--form-row-padding-block', sentinel: length, component: 'FormRow', select: '.a-form-row', read: style('padding-top'), expected: length },
  { token: '--form-row-padding-inline', sentinel: length, component: 'FormRow', select: '.a-form-row', read: style('padding-left'), expected: length },
];

const bannerContent = '.a-banner-content';
const bannerIcon = '.a-banner-content > .a-icon';

const banner: PropagationCase[] = [
  radius('--banner-radius', 'Banner', '.a-banner, .a-banner-content'),
  { token: '--banner-padding-block', sentinel: length, component: 'Banner', select: bannerContent, read: style('padding-top'), expected: length },
  { token: '--banner-padding-inline', sentinel: length, component: 'Banner', select: bannerContent, read: style('padding-left'), expected: length },
  { token: '--banner-gap', sentinel: length, component: 'Banner', select: `${bannerContent}, .a-banner-main`, read: style('column-gap'), expected: length },
  { token: '--banner-body-min-inline-size', sentinel: length, component: 'Banner', select: '.a-banner-body', read: style('min-inline-size'), expected: `min(100%, ${length})` },
  { token: '--banner-icon-size', sentinel: length, component: 'Banner', select: bannerIcon, read: style('width'), expected: length },
  { token: '--banner-icon-block-size', sentinel: length, component: 'Banner', select: bannerIcon, read: style('height'), expected: length },
  { token: '--banner-title-font', sentinel: font, component: 'Banner', select: '.a-banner-title', read: style('font-size'), expected: '21px' },
  { token: '--banner-title-tracking', sentinel: length, component: 'Banner', select: '.a-banner-title', read: style('letter-spacing'), expected: length },
  { token: '--banner-font', sentinel: font, component: 'Banner', select: '.a-banner-body > div', read: style('font-size'), expected: '21px' },
  { token: '--banner-tracking', sentinel: length, component: 'Banner', select: '.a-banner-body > div', read: style('letter-spacing'), expected: length },
  { token: '--banner-color', sentinel: color, component: 'Banner', select: '.a-banner-body > div', read: style('color'), expected: color },
  { token: '--banner-bg-info', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="info"] .a-banner-content', read: style('background-color'), expected: color, unchanged: '.a-banner:not([data-tone="info"]) .a-banner-content' },
  { token: '--banner-ink-info', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="info"] .a-banner-content > .a-icon', read: style('color'), expected: color, unchanged: '.a-banner:not([data-tone="info"]) .a-banner-content > .a-icon' },
  { token: '--banner-bg-success', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="success"] .a-banner-content', read: style('background-color'), expected: color, unchanged: '.a-banner:not([data-tone="success"]) .a-banner-content' },
  { token: '--banner-ink-success', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="success"] .a-banner-content > .a-icon', read: style('color'), expected: color, unchanged: '.a-banner:not([data-tone="success"]) .a-banner-content > .a-icon' },
  { token: '--banner-bg-warning', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="warning"] .a-banner-content', read: style('background-color'), expected: color, unchanged: '.a-banner:not([data-tone="warning"]) .a-banner-content' },
  { token: '--banner-ink-warning', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="warning"] .a-banner-content > .a-icon', read: style('color'), expected: color, unchanged: '.a-banner:not([data-tone="warning"]) .a-banner-content > .a-icon' },
  { token: '--banner-bg-critical', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="critical"] .a-banner-content', read: style('background-color'), expected: color, unchanged: '.a-banner:not([data-tone="critical"]) .a-banner-content' },
  { token: '--banner-ink-critical', sentinel: color, component: 'Banner', select: '.a-banner[data-tone="critical"] .a-banner-content > .a-icon', read: style('color'), expected: color, unchanged: '.a-banner:not([data-tone="critical"]) .a-banner-content > .a-icon' },
];

const switchTrack = '.a-switch-track';
const onTrack = '.a-switch[data-selected] .a-switch-track';
const offTrack = '.a-switch:not([data-selected]) .a-switch-track';
const plainTrack = '.a-switch:not([data-selected], [data-invalid]) .a-switch-track';
const invalidTrack = '.a-switch[data-invalid]:not([data-selected]) .a-switch-track';
const onThumb = '.a-switch[data-selected] .a-switch-thumb';
const offThumb = '.a-switch:not([data-selected]) .a-switch-thumb';

const switchCases: PropagationCase[] = [
  { token: '--switch-gap', sentinel: length, component: 'Switch', select: '.a-switch', read: style('column-gap'), expected: length },
  { token: '--switch-text-gap', sentinel: length, component: 'Switch', select: '.a-switch-description, .a-switch-error', read: style('margin-block-start'), expected: length },
  { token: '--switch-min-block-size', sentinel: '70px', component: 'Switch', select: '.a-switch-label', read: style('min-height'), expected: '70px' },
  { token: '--switch-font', sentinel: font, component: 'Switch', select: '.a-switch-label', read: style('font-size'), expected: '21px' },
  { token: '--switch-tracking', sentinel: length, component: 'Switch', select: '.a-switch-label', read: style('letter-spacing'), expected: length },
  { token: '--switch-color', sentinel: color, component: 'Switch', select: '.a-switch-label', read: style('color'), expected: color },
  { token: '--switch-help-font', sentinel: font, component: 'Switch', select: '.a-switch-description, .a-switch-error', read: style('font-size'), expected: '21px' },
  { token: '--switch-help-tracking', sentinel: length, component: 'Switch', select: '.a-switch-description, .a-switch-error', read: style('letter-spacing'), expected: length },
  { token: '--switch-description-color', sentinel: color, component: 'Switch', select: '.a-switch-description', read: style('color'), expected: color },
  { token: '--switch-error-color', sentinel: color, component: 'Switch', select: '.a-switch-error', read: style('color'), expected: color },
  { token: '--switch-disabled-opacity', sentinel: '0.7', component: 'Switch', select: '.a-switch[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-switch:not([data-disabled])' },
  { token: '--switch-track-inline-size', sentinel: '77px', component: 'Switch', select: switchTrack, read: style('width'), expected: '77px' },
  { token: '--switch-track-block-size', sentinel: '33px', component: 'Switch', select: switchTrack, read: style('height'), expected: '33px' },
  radius('--switch-track-radius', 'Switch', `${switchTrack}, .a-switch-thumb`),
  { token: '--switch-track-border-width', sentinel: length, component: 'Switch', select: switchTrack, read: style('border-left-width'), expected: length },
  { token: '--switch-track-bg', sentinel: color, component: 'Switch', select: offTrack, read: style('background-color'), expected: color, unchanged: onTrack },
  { token: '--switch-track-border', sentinel: color, component: 'Switch', select: plainTrack, read: style('border-left-color'), expected: color, unchanged: onTrack },
  { token: '--switch-track-border-invalid', sentinel: color, component: 'Switch', select: invalidTrack, read: style('border-left-color'), expected: color, unchanged: plainTrack },
  { token: '--switch-track-bg-on', sentinel: color, component: 'Switch', select: onTrack, read: style('background-color'), expected: color, unchanged: offTrack },
  { token: '--switch-thumb-gap', sentinel: '5px', component: 'Switch', select: '.a-switch-thumb', read: style('inset-block-start'), expected: '5px' },
  { token: '--switch-thumb-bg', sentinel: color, component: 'Switch', select: offThumb, read: style('background-color'), expected: color, unchanged: onThumb },
  { token: '--switch-thumb-bg-on', sentinel: color, component: 'Switch', select: onThumb, read: style('background-color'), expected: color, unchanged: offThumb },
  { token: '--switch-thumb-shadow', sentinel: shadow, component: 'Switch', select: '.a-switch-thumb', read: style('box-shadow'), expected: shadowComputed },
  { token: '--switch-thumb-duration', sentinel: '0.7s', component: 'Switch', select: '.a-switch-thumb', read: style('transition-duration'), expected: '0.7s' },
  { token: '--switch-thumb-easing', sentinel: 'linear', component: 'Switch', select: '.a-switch-thumb', read: style('transition-timing-function'), expected: 'linear' },
];

const areaInput = '.a-text-area-input';
const areaHelp = '.a-text-area-description, .a-text-area-error';
const invalidArea = '.a-text-area[data-invalid] .a-text-area-input';
const validArea = '.a-text-area:not([data-invalid]) .a-text-area-input';

const textArea: PropagationCase[] = [
  { token: '--text-area-gap', sentinel: length, component: 'TextArea', select: '.a-text-area', read: style('row-gap'), expected: length },
  { token: '--text-area-label-font', sentinel: font, component: 'TextArea', select: '.a-text-area-label', read: style('font-size'), expected: '21px' },
  { token: '--text-area-label-tracking', sentinel: length, component: 'TextArea', select: '.a-text-area-label', read: style('letter-spacing'), expected: length },
  { token: '--text-area-label-color', sentinel: color, component: 'TextArea', select: '.a-text-area-label', read: style('color'), expected: color },
  { token: '--text-area-padding-inline', sentinel: length, component: 'TextArea', select: areaInput, read: style('padding-left'), expected: length },
  { token: '--text-area-padding-block', sentinel: length, component: 'TextArea', select: areaInput, read: style('padding-top'), expected: length },
  radius('--text-area-radius', 'TextArea', areaInput),
  { token: '--text-area-border-width', sentinel: length, component: 'TextArea', select: areaInput, read: style('border-left-width'), expected: length },
  { token: '--text-area-border', sentinel: color, component: 'TextArea', select: validArea, read: style('border-left-color'), expected: color, unchanged: invalidArea },
  { token: '--text-area-border-invalid', sentinel: color, component: 'TextArea', select: invalidArea, read: style('border-left-color'), expected: color, unchanged: validArea },
  { token: '--text-area-bg', sentinel: color, component: 'TextArea', select: areaInput, read: style('background-color'), expected: color },
  { token: '--text-area-color', sentinel: color, component: 'TextArea', select: areaInput, read: style('color'), expected: color },
  { token: '--text-area-font', sentinel: font, component: 'TextArea', select: areaInput, read: style('font-size'), expected: '21px' },
  { token: '--text-area-tracking', sentinel: length, component: 'TextArea', select: areaInput, read: style('letter-spacing'), expected: length },
  { token: '--text-area-placeholder-color', sentinel: color, component: 'TextArea', select: `${areaInput}[placeholder]`, read: (el) => getComputedStyle(el, '::placeholder').getPropertyValue('color'), expected: color },
  { token: '--text-area-help-font', sentinel: font, component: 'TextArea', select: areaHelp, read: style('font-size'), expected: '21px' },
  { token: '--text-area-help-tracking', sentinel: length, component: 'TextArea', select: areaHelp, read: style('letter-spacing'), expected: length },
  { token: '--text-area-description-color', sentinel: color, component: 'TextArea', select: '.a-text-area-description', read: style('color'), expected: color },
  { token: '--text-area-error-color', sentinel: color, component: 'TextArea', select: '.a-text-area-error', read: style('color'), expected: color },
  { token: '--text-area-disabled-opacity', sentinel: '0.7', component: 'TextArea', select: '.a-text-area[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-text-area:not([data-disabled])' },
];

const numberGroup = '.a-number-field-group';
const numberInput = '.a-number-field-input';
const numberHelp = '.a-number-field-description, .a-number-field-error';
const numberStep = '.a-number-field-step';
const invalidNumber = '.a-number-field[data-invalid] .a-number-field-group';
const validNumber = '.a-number-field:not([data-invalid]) .a-number-field-group';
const hoverFirstStep = async () => {
  const step = document.querySelector('[data-gallery-render] .a-number-field:not([data-disabled]) .a-number-field-step:not([data-disabled])');
  if (!step) throw new Error('no step button to hover');
  await userEvent.hover(step);
  await waitForHover(step);
};
/** Marks the first enabled step button pressed, as a held pointer would. */
const pressFirstStep = async () => {
  const step = document.querySelector('[data-gallery-render] .a-number-field:not([data-disabled]) .a-number-field-step:not([data-disabled])');
  if (!step) throw new Error('no step button to press');
  step.setAttribute('data-pressed', 'true');
};

const numberField: PropagationCase[] = [
  { token: '--number-field-gap', sentinel: length, component: 'NumberField', select: '.a-number-field', read: style('row-gap'), expected: length },
  { token: '--number-field-label-font', sentinel: font, component: 'NumberField', select: '.a-number-field-label', read: style('font-size'), expected: '21px' },
  { token: '--number-field-label-tracking', sentinel: length, component: 'NumberField', select: '.a-number-field-label', read: style('letter-spacing'), expected: length },
  { token: '--number-field-label-color', sentinel: color, component: 'NumberField', select: '.a-number-field-label', read: style('color'), expected: color },
  { token: '--number-field-min-block-size', sentinel: '70px', component: 'NumberField', select: numberGroup, read: style('min-height'), expected: '70px' },
  { token: '--number-field-padding-inline', sentinel: length, component: 'NumberField', select: numberInput, read: style('padding-left'), expected: length },
  radius('--number-field-radius', 'NumberField', numberGroup),
  { token: '--number-field-border-width', sentinel: length, component: 'NumberField', select: `${numberGroup}, ${numberStep}`, read: (el) => getComputedStyle(el).getPropertyValue(el.matches(numberStep) ? 'border-inline-start-width' : 'border-left-width'), expected: length },
  { token: '--number-field-border', sentinel: color, component: 'NumberField', select: validNumber, read: style('border-left-color'), expected: color, unchanged: invalidNumber },
  { token: '--number-field-border-invalid', sentinel: color, component: 'NumberField', select: invalidNumber, read: style('border-left-color'), expected: color, unchanged: validNumber },
  { token: '--number-field-bg', sentinel: color, component: 'NumberField', select: numberGroup, read: style('background-color'), expected: color },
  { token: '--number-field-color', sentinel: color, component: 'NumberField', select: numberInput, read: style('color'), expected: color },
  { token: '--number-field-font', sentinel: font, component: 'NumberField', select: numberInput, read: style('font-size'), expected: '21px' },
  { token: '--number-field-tracking', sentinel: length, component: 'NumberField', select: numberInput, read: style('letter-spacing'), expected: length },
  { token: '--number-field-help-font', sentinel: font, component: 'NumberField', select: numberHelp, read: style('font-size'), expected: '21px' },
  { token: '--number-field-help-tracking', sentinel: length, component: 'NumberField', select: numberHelp, read: style('letter-spacing'), expected: length },
  { token: '--number-field-description-color', sentinel: color, component: 'NumberField', select: '.a-number-field-description', read: style('color'), expected: color },
  { token: '--number-field-error-color', sentinel: color, component: 'NumberField', select: '.a-number-field-error', read: style('color'), expected: color },
  { token: '--number-field-disabled-opacity', sentinel: '0.7', component: 'NumberField', select: '.a-number-field[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-number-field:not([data-disabled])' },
  { token: '--number-field-step-inline-size', sentinel: '70px', component: 'NumberField', select: numberStep, read: style('width'), expected: '70px' },
  { token: '--number-field-step-icon-size', sentinel: length, component: 'NumberField', select: `${numberStep} .a-icon`, read: style('width'), expected: length },
  { token: '--number-field-step-color', sentinel: color, component: 'NumberField', select: numberStep, read: style('color'), expected: color },
  { token: '--number-field-step-bg-hover', sentinel: color, component: 'NumberField', select: `${numberStep}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverFirstStep },
  { token: '--number-field-step-bg-pressed', sentinel: color, component: 'NumberField', select: `${numberStep}[data-pressed]`, read: style('background-color'), expected: color, setup: pressFirstStep },
  { token: '--number-field-step-divider', sentinel: color, component: 'NumberField', select: numberStep, read: style('border-inline-start-color'), expected: color },
  { token: '--number-field-step-disabled-opacity', sentinel: '0.7', component: 'NumberField', select: '.a-number-field:not([data-disabled]) .a-number-field-step[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-number-field-step:not([data-disabled])' },
];

const segmentGroup = '.a-segmented-control-group';
const segment = '.a-segmented-control-segment';
const selectedSegment = `${segment}[data-selected]`;
const plainSegment = `${segment}:not([data-selected])`;
const hoverPlainSegment = async () => {
  const el = document.querySelector(`[data-gallery-render] .a-segmented-control-group:not([data-disabled]) ${plainSegment}`);
  if (!el) throw new Error('no segment to hover');
  await userEvent.hover(el);
  await waitForHover(el);
};

const segmentedControl: PropagationCase[] = [
  { token: '--segmented-control-gap', sentinel: length, component: 'SegmentedControl', select: '.a-segmented-control', read: style('row-gap'), expected: length },
  { token: '--segmented-control-label-font', sentinel: font, component: 'SegmentedControl', select: '.a-segmented-control-label', read: style('font-size'), expected: '21px' },
  { token: '--segmented-control-label-tracking', sentinel: length, component: 'SegmentedControl', select: '.a-segmented-control-label', read: style('letter-spacing'), expected: length },
  { token: '--segmented-control-label-color', sentinel: color, component: 'SegmentedControl', select: '.a-segmented-control-label', read: style('color'), expected: color },
  radius('--segmented-control-radius', 'SegmentedControl', `${segmentGroup}, ${segment}`),
  { token: '--segmented-control-padding', sentinel: length, component: 'SegmentedControl', select: segmentGroup, read: style('padding-left'), expected: length },
  { token: '--segmented-control-bg', sentinel: color, component: 'SegmentedControl', select: segmentGroup, read: style('background-color'), expected: color },
  { token: '--segmented-control-disabled-opacity', sentinel: '0.7', component: 'SegmentedControl', select: `${segmentGroup}[data-disabled]`, read: style('opacity'), expected: '0.7', unchanged: `${segmentGroup}:not([data-disabled])` },
  { token: '--segmented-control-forced-outline', sentinel: forcedOutline, component: 'SegmentedControl', select: segmentGroup, read: style('outline-width'), expected: length, setup: forcedColors },
  { token: '--segmented-control-segment-block-size', sentinel: '70px', component: 'SegmentedControl', select: segment, read: style('min-height'), expected: '70px' },
  { token: '--segmented-control-segment-padding-inline', sentinel: length, component: 'SegmentedControl', select: segment, read: style('padding-left'), expected: length },
  { token: '--segmented-control-segment-gap', sentinel: length, component: 'SegmentedControl', select: segment, read: style('column-gap'), expected: length },
  { token: '--segmented-control-segment-font', sentinel: font, component: 'SegmentedControl', select: segment, read: style('font-size'), expected: '21px' },
  { token: '--segmented-control-segment-tracking', sentinel: length, component: 'SegmentedControl', select: segment, read: style('letter-spacing'), expected: length },
  { token: '--segmented-control-segment-color', sentinel: color, component: 'SegmentedControl', select: plainSegment, read: style('color'), expected: color, unchanged: selectedSegment },
  { token: '--segmented-control-segment-icon-size', sentinel: length, component: 'SegmentedControl', select: `${segment} .a-icon`, read: style('width'), expected: length },
  { token: '--segmented-control-segment-bg-hover', sentinel: color, component: 'SegmentedControl', select: `${plainSegment}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverPlainSegment },
  { token: '--segmented-control-selected-bg', sentinel: color, component: 'SegmentedControl', select: selectedSegment, read: style('background-color'), expected: color, unchanged: plainSegment },
  { token: '--segmented-control-selected-color', sentinel: color, component: 'SegmentedControl', select: selectedSegment, read: style('color'), expected: color, unchanged: plainSegment },
  { token: '--segmented-control-selected-shadow', sentinel: shadow, component: 'SegmentedControl', select: selectedSegment, read: style('box-shadow'), expected: shadowComputed, unchanged: plainSegment },
];

const selectTrigger = '.a-select-trigger';
const selectHelp = '.a-select-description, .a-select-error';
const invalidTrigger = '.a-select[data-invalid] .a-select-trigger';
const validTrigger = '.a-select:not([data-invalid]) .a-select-trigger';
const selectItem = '.a-select-item';
const waitForSelectItem = () => waitForMenuItem(selectItem);
/** Hovers the first row of the open list and waits for React Aria to mark it. */
const hoverSelectItem = async () => {
  const item = await waitForSelectItem();
  await userEvent.hover(item);
  await waitForHover(item);
};

const select: PropagationCase[] = [
  { token: '--select-gap', sentinel: length, component: 'Select', select: '.a-select', read: style('row-gap'), expected: length },
  { token: '--select-label-font', sentinel: font, component: 'Select', select: '.a-select-label', read: style('font-size'), expected: '21px' },
  { token: '--select-label-tracking', sentinel: length, component: 'Select', select: '.a-select-label', read: style('letter-spacing'), expected: length },
  { token: '--select-label-color', sentinel: color, component: 'Select', select: '.a-select-label', read: style('color'), expected: color },
  { token: '--select-min-block-size', sentinel: '70px', component: 'Select', select: selectTrigger, read: style('min-height'), expected: '70px' },
  { token: '--select-padding-inline', sentinel: length, component: 'Select', select: selectTrigger, read: style('padding-left'), expected: length },
  radius('--select-radius', 'Select', selectTrigger),
  { token: '--select-border-width', sentinel: length, component: 'Select', select: selectTrigger, read: style('border-left-width'), expected: length },
  { token: '--select-border', sentinel: color, component: 'Select', select: validTrigger, read: style('border-left-color'), expected: color, unchanged: invalidTrigger },
  { token: '--select-border-invalid', sentinel: color, component: 'Select', select: invalidTrigger, read: style('border-left-color'), expected: color, unchanged: validTrigger },
  { token: '--select-bg', sentinel: color, component: 'Select', select: selectTrigger, read: style('background-color'), expected: color },
  { token: '--select-color', sentinel: color, component: 'Select', select: '.a-select-value:not([data-placeholder])', read: style('color'), expected: color, unchanged: '.a-select-value[data-placeholder]' },
  { token: '--select-font', sentinel: font, component: 'Select', select: selectTrigger, read: style('font-size'), expected: '21px' },
  { token: '--select-tracking', sentinel: length, component: 'Select', select: selectTrigger, read: style('letter-spacing'), expected: length },
  { token: '--select-placeholder-color', sentinel: color, component: 'Select', select: '.a-select-value[data-placeholder]', read: style('color'), expected: color, unchanged: '.a-select-value:not([data-placeholder])' },
  { token: '--select-help-font', sentinel: font, component: 'Select', select: selectHelp, read: style('font-size'), expected: '21px' },
  { token: '--select-help-tracking', sentinel: length, component: 'Select', select: selectHelp, read: style('letter-spacing'), expected: length },
  { token: '--select-description-color', sentinel: color, component: 'Select', select: '.a-select-description', read: style('color'), expected: color },
  { token: '--select-error-color', sentinel: color, component: 'Select', select: '.a-select-error', read: style('color'), expected: color },
  { token: '--select-disabled-opacity', sentinel: '0.7', component: 'Select', select: '.a-select[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-select:not([data-disabled])' },
  { token: '--select-trigger-gap', sentinel: length, component: 'Select', select: selectTrigger, read: style('column-gap'), expected: length },
  { token: '--select-chevron-size', sentinel: length, component: 'Select', select: `${selectTrigger} .a-icon`, read: style('width'), expected: length },
  { token: '--select-chevron-color', sentinel: color, component: 'Select', select: `${selectTrigger} .a-icon`, read: style('color'), expected: color },
  { token: '--select-popover-radius', sentinel: length, component: 'Select', select: '.a-select-popover', read: style('border-top-left-radius'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-popover-padding', sentinel: length, component: 'Select', select: '.a-select-list', read: style('padding-block-start'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-radius', sentinel: length, component: 'Select', select: selectItem, read: style('border-top-left-radius'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-padding-inline', sentinel: length, component: 'Select', select: selectItem, read: style('padding-inline-start'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-padding-block', sentinel: length, component: 'Select', select: selectItem, read: style('padding-block-start'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-gap', sentinel: length, component: 'Select', select: selectItem, read: style('column-gap'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-color', sentinel: color, component: 'Select', select: selectItem, read: style('color'), expected: color, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-bg-hover', sentinel: color, component: 'Select', select: `${selectItem}[data-hovered]`, read: style('background-color'), expected: color, setup: hoverSelectItem },
  { token: '--select-item-font', sentinel: font, component: 'Select', select: selectItem, read: style('font-size'), expected: '21px', setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-tracking', sentinel: length, component: 'Select', select: selectItem, read: style('letter-spacing'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-description-font', sentinel: font, component: 'Select', select: '.a-select-item-description', read: style('font-size'), expected: '21px', setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-description-tracking', sentinel: length, component: 'Select', select: '.a-select-item-description', read: style('letter-spacing'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-description-color', sentinel: color, component: 'Select', select: '.a-select-item-description', read: style('color'), expected: color, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-check-size', sentinel: length, component: 'Select', select: '.a-select-item-check', read: style('width'), expected: length, setup: async () => void (await waitForSelectItem()) },
  { token: '--select-item-check-color', sentinel: color, component: 'Select', select: '.a-select-item-check', read: style('color'), expected: color, setup: async () => void (await waitForSelectItem()) },
];

/** Marks the first drop target as dragged over, as React Aria does while files hover it. */
const dragOver = async () => {
  const zone = document.querySelector('[data-gallery-render] .a-file-picker-zone');
  if (!zone) throw new Error('no drop target');
  zone.setAttribute('data-drop-target', 'true');
};
const fpZone = '.a-file-picker-zone';
const fpHelp = '.a-file-picker-description, .a-file-picker-hint, .a-file-picker-error';

const filePicker: PropagationCase[] = [
  { token: '--file-picker-gap', sentinel: length, component: 'FilePicker', select: '.a-file-picker', read: style('row-gap'), expected: length },
  { token: '--file-picker-gap', sentinel: length, component: 'FilePicker', select: fpZone, read: style('row-gap'), expected: length },
  { token: '--file-picker-padding-block', sentinel: length, component: 'FilePicker', select: fpZone, read: style('padding-block-start'), expected: length },
  { token: '--file-picker-padding-inline', sentinel: length, component: 'FilePicker', select: fpZone, read: style('padding-inline-start'), expected: length },
  radius('--file-picker-radius', 'FilePicker', fpZone),
  { token: '--file-picker-border-width', sentinel: length, component: 'FilePicker', select: fpZone, read: style('border-top-width'), expected: length },
  { token: '--file-picker-border-style', sentinel: 'dotted', component: 'FilePicker', select: `${fpZone}:not([data-drop-target])`, read: style('border-top-style'), expected: 'dotted' },
  { token: '--file-picker-border', sentinel: color, component: 'FilePicker', select: `${fpZone}:not([data-invalid])`, read: style('border-top-color'), expected: color, unchanged: `${fpZone}[data-invalid]` },
  { token: '--file-picker-border-invalid', sentinel: color, component: 'FilePicker', select: `${fpZone}[data-invalid]`, read: style('border-top-color'), expected: color, unchanged: `${fpZone}:not([data-invalid])` },
  { token: '--file-picker-bg', sentinel: color, component: 'FilePicker', select: `${fpZone}:not([data-drop-target])`, read: style('background-color'), expected: color },
  { token: '--file-picker-border-drop', sentinel: color, component: 'FilePicker', select: `${fpZone}[data-drop-target]`, read: style('border-top-color'), expected: color, setup: dragOver },
  { token: '--file-picker-bg-drop', sentinel: color, component: 'FilePicker', select: `${fpZone}[data-drop-target]`, read: style('background-color'), expected: color, setup: dragOver },
  { token: '--file-picker-icon-size', sentinel: length, component: 'FilePicker', select: `${fpZone} > .a-icon`, read: style('width'), expected: length },
  { token: '--file-picker-icon-color', sentinel: color, component: 'FilePicker', select: `${fpZone} > .a-icon`, read: style('color'), expected: color },
  { token: '--file-picker-label-font', sentinel: font, component: 'FilePicker', select: '.a-file-picker-label', read: style('font-size'), expected: '21px' },
  { token: '--file-picker-label-tracking', sentinel: length, component: 'FilePicker', select: '.a-file-picker-label', read: style('letter-spacing'), expected: length },
  { token: '--file-picker-label-color', sentinel: color, component: 'FilePicker', select: '.a-file-picker-label', read: style('color'), expected: color },
  { token: '--file-picker-help-font', sentinel: font, component: 'FilePicker', select: fpHelp, read: style('font-size'), expected: '21px' },
  { token: '--file-picker-help-tracking', sentinel: length, component: 'FilePicker', select: fpHelp, read: style('letter-spacing'), expected: length },
  { token: '--file-picker-description-color', sentinel: color, component: 'FilePicker', select: '.a-file-picker-description', read: style('color'), expected: color },
  { token: '--file-picker-hint-color', sentinel: color, component: 'FilePicker', select: '.a-file-picker-hint', read: style('color'), expected: color },
  { token: '--file-picker-error-color', sentinel: color, component: 'FilePicker', select: '.a-file-picker-error', read: style('color'), expected: color },
  { token: '--file-picker-disabled-opacity', sentinel: '0.7', component: 'FilePicker', select: '.a-file-picker[data-disabled]', read: style('opacity'), expected: '0.7', unchanged: '.a-file-picker:not([data-disabled])' },
];

/** Marks every card link as pressed, as React Aria does under the pointer, with the press transition off so the scale reads at once. */
const pressCards = async () => {
  const still = document.createElement('style');
  still.dataset.test = '';
  still.textContent = '.a-media-card-link { transition: none !important; }';
  document.head.append(still);
  for (const link of document.querySelectorAll('[data-gallery-render] .a-media-card-link')) link.setAttribute('data-pressed', 'true');
};
const mc = '.a-media-card';

const mediaCard: PropagationCase[] = [
  radius('--media-card-radius', 'MediaCard', `${mc}-link`),
  radius('--media-card-radius', 'MediaCard', `${mc}-layer`),
  { token: '--media-card-padding', sentinel: length, component: 'MediaCard', select: `${mc}-link`, read: style('padding-top'), expected: length },
  { token: '--media-card-gap', sentinel: length, component: 'MediaCard', select: `${mc}-link`, read: style('row-gap'), expected: length },
  { token: '--media-card-press-scale', sentinel: '0.5', component: 'MediaCard', select: `${mc}-link[data-pressed]`, read: style('transform'), expected: 'matrix(0.5, 0, 0, 0.5, 0, 0)', setup: pressCards },
  { token: '--media-card-media-aspect', sentinel: '7 / 1', component: 'MediaCard', select: `${mc}-media`, read: style('aspect-ratio'), expected: '7 / 1' },
  radius('--media-card-media-radius', 'MediaCard', `${mc}-media`),
  { token: '--media-card-panel-bg', sentinel: color, component: 'MediaCard', select: `${mc}-media`, read: style('background-color'), expected: color },
  { token: '--media-card-panel-padding', sentinel: length, component: 'MediaCard', select: `${mc}-media[data-fill="panel"]`, read: style('padding-top'), expected: length },
  { token: '--media-card-excerpt-font', sentinel: font, component: 'MediaCard', select: `${mc}-excerpt`, read: style('font-size'), expected: '21px' },
  { token: '--media-card-excerpt-tracking', sentinel: length, component: 'MediaCard', select: `${mc}-excerpt`, read: style('letter-spacing'), expected: length },
  { token: '--media-card-excerpt-color', sentinel: color, component: 'MediaCard', select: `${mc}-excerpt`, read: style('color'), expected: color },
  { token: '--media-card-excerpt-lines', sentinel: '7', component: 'MediaCard', select: `${mc}-excerpt`, read: style('-webkit-line-clamp'), expected: '7' },
  { token: '--media-card-excerpt-mask', sentinel: gradient, component: 'MediaCard', select: `${mc}-excerpt`, read: style('mask-image'), expected: gradient },
  { token: '--media-card-status-inset', sentinel: length, component: 'MediaCard', select: `${mc}-status`, read: style('top'), expected: length },
  { token: '--media-card-status-max-inline-size', sentinel: length, component: 'MediaCard', select: `${mc}-status`, read: style('max-width'), expected: length },
  { token: '--media-card-status-padding-block', sentinel: length, component: 'MediaCard', select: `${mc}-status`, read: style('padding-top'), expected: length },
  { token: '--media-card-status-padding-inline', sentinel: length, component: 'MediaCard', select: `${mc}-status`, read: style('padding-left'), expected: length },
  radius('--media-card-status-radius', 'MediaCard', `${mc}-status`),
  { token: '--media-card-status-bg', sentinel: color, component: 'MediaCard', select: `${mc}-status`, read: style('background-color'), expected: color },
  { token: '--media-card-status-color', sentinel: color, component: 'MediaCard', select: `${mc}-status`, read: style('color'), expected: color },
  { token: '--media-card-status-font', sentinel: font, component: 'MediaCard', select: `${mc}-status`, read: style('font-size'), expected: '21px' },
  { token: '--media-card-body-padding-inline', sentinel: length, component: 'MediaCard', select: `${mc}-body`, read: style('padding-left'), expected: length },
  { token: '--media-card-body-padding-block', sentinel: length, component: 'MediaCard', select: `${mc}-body`, read: style('padding-top'), expected: length },
  { token: '--media-card-body-gap', sentinel: length, component: 'MediaCard', select: `${mc}-body`, read: style('row-gap'), expected: length },
  { token: '--media-card-title-font', sentinel: font, component: 'MediaCard', select: `${mc}-title`, read: style('font-size'), expected: '21px' },
  { token: '--media-card-title-tracking', sentinel: length, component: 'MediaCard', select: `${mc}-title`, read: style('letter-spacing'), expected: length },
  { token: '--media-card-title-color', sentinel: color, component: 'MediaCard', select: `${mc}-title`, read: style('color'), expected: color },
  { token: '--media-card-title-lines', sentinel: '7', component: 'MediaCard', select: `${mc}-title`, read: style('-webkit-line-clamp'), expected: '7' },
  { token: '--media-card-subtitle-font', sentinel: font, component: 'MediaCard', select: `${mc}-subtitle`, read: style('font-size'), expected: '21px' },
  { token: '--media-card-subtitle-tracking', sentinel: length, component: 'MediaCard', select: `${mc}-subtitle`, read: style('letter-spacing'), expected: length },
  { token: '--media-card-subtitle-color', sentinel: color, component: 'MediaCard', select: `${mc}-subtitle`, read: style('color'), expected: color },
  { token: '--media-card-meta-font', sentinel: font, component: 'MediaCard', select: `${mc}-meta`, read: style('font-size'), expected: '21px' },
  { token: '--media-card-meta-tracking', sentinel: length, component: 'MediaCard', select: `${mc}-meta`, read: style('letter-spacing'), expected: length },
  { token: '--media-card-meta-color', sentinel: color, component: 'MediaCard', select: `${mc}-meta`, read: style('color'), expected: color },
  { token: '--media-card-stack-offset', sentinel: length, component: 'MediaCard', select: `${mc}-layer[data-depth="1"]`, read: style('top'), expected: length },
  { token: '--media-card-stack-room', sentinel: length, component: 'MediaCard', select: mc, read: style('padding-bottom'), expected: length },
  { token: '--media-card-stack-inset', sentinel: length, component: 'MediaCard', select: `${mc}-layer[data-depth="1"]`, read: style('left'), expected: length },
  { token: '--media-card-stack-inset-deep', sentinel: length, component: 'MediaCard', select: `${mc}-layer[data-depth="2"]`, read: style('left'), expected: length },
  { token: '--media-card-stack-bg', sentinel: color, component: 'MediaCard', select: `${mc}-layer`, read: style('background-color'), expected: color },
  { token: '--media-card-stack-border-width', sentinel: length, component: 'MediaCard', select: `${mc}-layer`, read: style('border-top-width'), expected: length },
  { token: '--media-card-stack-border', sentinel: color, component: 'MediaCard', select: `${mc}-layer`, read: style('border-top-color'), expected: color },
];

const mediaFrame: PropagationCase[] = [
  radius('--media-frame-radius', 'MediaFrame', '.a-media-frame-media'),
  { token: '--media-frame-max-block-size', sentinel: length, component: 'MediaFrame', select: '.a-media-frame-media:not([data-kind="pdf"])', read: style('max-height'), expected: length },
  { token: '--media-frame-bg', sentinel: color, component: 'MediaFrame', select: '.a-media-frame-media', read: style('background-color'), expected: color },
  { token: '--media-frame-document-block-size', sentinel: length, component: 'MediaFrame', select: '.a-media-frame-media[data-kind="pdf"]', read: style('height'), expected: length },
];

const prose: PropagationCase[] = [
  { token: '--prose-font', sentinel: font, component: 'Prose', select: '.a-prose', read: style('font-size'), expected: '21px' },
  { token: '--prose-tracking', sentinel: length, component: 'Prose', select: '.a-prose:not([data-mono])', read: style('letter-spacing'), expected: length, unchanged: '.a-prose[data-mono]' },
  { token: '--prose-color', sentinel: color, component: 'Prose', select: '.a-prose', read: style('color'), expected: color },
  { token: '--prose-mono-family', sentinel: 'serif', component: 'Prose', select: '.a-prose[data-mono]', read: style('font-family'), expected: 'serif', unchanged: '.a-prose:not([data-mono])' },
  { token: '--prose-mono-tracking', sentinel: length, component: 'Prose', select: '.a-prose[data-mono]', read: style('letter-spacing'), expected: length, unchanged: '.a-prose:not([data-mono])' },
  { token: '--prose-measure', sentinel: length, component: 'Prose', select: '.a-prose', read: style('max-width'), expected: length },
];

const system: PropagationCase[] = [
  {
    token: '--type-body',
    sentinel: 'italic 400 21px/1 serif',
    component: 'Text',
    select: '.a-text[data-variant="body"]',
    read: style('font-size'),
    expected: '21px',
    unchanged: '.a-text[data-variant="headline"]',
  },
];

export const cases: PropagationCase[] = [...layout, ...icon, ...text, ...surface, ...button, ...card, ...link, ...appShell, ...sidebar, ...toolbar, ...searchField, ...tabBar, ...scrollEdge, ...pageHeader, ...sheet, ...menu, ...commandPalette, ...symbol, ...dot, dotForced, ...logo, ...qrCode, ...badge, badgeForced, ...separator, ...section, ...list, ...checkCircle, ...tile, ...timeline, ...carousel, ...progressBar, ...meter, ...dayStrip, dayStripForced, ...lineChart, ...barChart, ...sparkline, ...map, ...progressRing, ...statusLabel, ...textField, ...checkbox, ...form, ...banner, ...switchCases, ...textArea, ...numberField, ...segmentedControl, ...select, ...filePicker, ...mediaCard, ...mediaFrame, ...prose, ...system, ...dateTimeField, ...monthGrid, monthGridForced];
