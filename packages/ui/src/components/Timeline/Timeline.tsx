import type { ReactNode } from 'react';
import type { IconName } from '../../icons/names';
import { Dot } from '../Dot/Dot';
import type { SymbolHue } from '../Symbol/Symbol';

export interface TimelineEvent {
  id: string;
  /** Not drawn here: a pattern can use it for a `Symbol` of its own. */
  icon?: IconName;
  title: ReactNode;
  /** Already formatted, such as "18 min ago". */
  when: string;
  /** The dot's hue. Gray when unset. */
  hue?: SymbolHue;
}

export interface TimelineProps {
  /** In the order they are shown, usually newest first. */
  events: TimelineEvent[];
}

/** Activity over time: a dot for each event on a rail that runs from the first to the last. */
export function Timeline({ events }: TimelineProps) {
  return (
    <ol className="a-timeline" role="list">
      {events.map((event) => (
        <li key={event.id} className="a-timeline-event">
          <span className="a-timeline-marker">
            <Dot hue={event.hue ?? 'gray'} />
          </span>
          <div className="a-timeline-body">
            <div className="a-timeline-title">{event.title}</div>
            <div className="a-timeline-when">{event.when}</div>
          </div>
        </li>
      ))}
    </ol>
  );
}

Timeline.options = {};
