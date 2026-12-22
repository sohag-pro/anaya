/** The blur budget of the design doc, §5.3. */

/** The elements under `root` whose computed `backdrop-filter` has a blur wider than 0 px. */
function blurredSurfaces(root: Element): Element[] {
  return [...root.querySelectorAll('*')].filter((el) => {
    const match = getComputedStyle(el).backdropFilter.match(/blur\(\s*(\d+(?:\.\d+)?)px\s*\)/);
    return match !== null && Number.parseFloat(match[1]!) > 0;
  });
}

/** Count elements under `root` with `backdrop-filter: blur(N px)` where N > 0. */
export function countBlurredSurfaces(root: Element): number {
  return blurredSurfaces(root).length;
}

/** Throws with the count and contributing selectors if blur count exceeds `budget` (default 16). */
export function expectBlurWithinBudget(root: Element, budget = 16): void {
  const contributors = blurredSurfaces(root).map(selectorFor);
  if (contributors.length > budget) {
    throw new Error(`Blur budget exceeded: ${contributors.length} / ${budget}. Contributors:\n${contributors.join('\n')}`);
  }
}

/** Tag, classes and the first data attribute, such as `div.a-surface[data-material='thick']`. */
function selectorFor(el: Element): string {
  const classes = [...el.classList].map((name) => `.${name}`).join('');
  const data = [...el.attributes].find((attribute) => attribute.name.startsWith('data-'));
  return `${el.localName}${classes}${data ? `[${data.name}='${data.value}']` : ''}`;
}
