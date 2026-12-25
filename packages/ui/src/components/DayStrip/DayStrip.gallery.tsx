import { defineGallery } from '../../gallery';
import { DayStrip, type DayStripDay, type DayStripTone } from './DayStrip';

const weekdays = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

// Fictional history for one service: tracking began 78 days ago, with a few rough days since.
const rough: Record<number, { tone: DayStripTone; up: string; outages: number }> = {
  21: { tone: 'warning', up: '99.20%', outages: 1 },
  37: { tone: 'critical', up: '94.10%', outages: 3 },
  38: { tone: 'warning', up: '99.60%', outages: 1 },
  64: { tone: 'warning', up: '98.90%', outages: 2 },
  83: { tone: 'critical', up: '97.40%', outages: 1 },
};

/** Ninety days ending on a fixed date, so the gallery and its screenshot never change. */
export const sampleDays: DayStripDay[] = Array.from({ length: 90 }, (_, index) => {
  const date = new Date(Date.UTC(2026, 11, 25 - 89 + index));
  const iso = date.toISOString().slice(0, 10);
  const when = `${weekdays[date.getUTCDay()]} ${date.getUTCDate()} ${months[date.getUTCMonth()]}`;
  if (index < 12) return { date: iso, tone: 'none', label: `${when}: no data` };
  const day = rough[index];
  if (day) {
    const outages = day.outages === 1 ? '1 outage' : `${day.outages} outages`;
    return { date: iso, tone: day.tone, label: `${when}: ${day.up} up, ${outages}` };
  }
  return { date: iso, tone: 'success', label: `${when}: 100% up` };
});

export default [
  defineGallery({
    name: 'DayStrip',
    options: DayStrip.options,
    render: () => (
      <DayStrip label="Photo library uptime, last 90 days" days={sampleDays} startLabel="90 days ago" endLabel="Today" />
    ),
  }),
];
