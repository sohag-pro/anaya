import { Children, isValidElement, type KeyboardEvent, type ReactNode } from 'react';

export interface CarouselProps {
  children: ReactNode;
  /** Names the region, such as "Needs you". */
  ariaLabel: string;
}

const reducesMotion = () =>
  document.documentElement.dataset.motion === 'reduced' || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/** A horizontal row that snaps to each item. The left and right arrow keys move one item while the row has focus. */
export function Carousel({ children, ariaLabel }: CarouselProps) {
  function handleKey(event: KeyboardEvent<HTMLOListElement>) {
    // Arrow keys inside an item belong to its controls, and modified arrows to the browser (Alt+Left goes back).
    if (event.target !== event.currentTarget || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    const scroller = event.currentTarget;
    const item = scroller.firstElementChild;
    if (!(item instanceof HTMLElement)) return;
    event.preventDefault();
    // Arrow keys and `left` are both physical, so the same sign is right in either writing direction.
    const step = item.offsetWidth + Number.parseFloat(getComputedStyle(scroller).columnGap);
    scroller.scrollBy({ left: event.key === 'ArrowRight' ? step : -step, behavior: reducesMotion() ? 'instant' : 'smooth' });
  }

  return (
    <section className="a-carousel" aria-label={ariaLabel}>
      {/* The scroller takes focus itself: a scrollable region must be reachable from the keyboard (axe). */}
      <ol className="a-carousel-track" role="list" tabIndex={0} onKeyDown={handleKey}>
        {/* toArray drops false and null, which would otherwise become empty slides. */}
        {Children.toArray(children).map((child, index) => (
          <li key={isValidElement(child) ? child.key : index} className="a-carousel-item">
            {child}
          </li>
        ))}
      </ol>
    </section>
  );
}

Carousel.options = {};
