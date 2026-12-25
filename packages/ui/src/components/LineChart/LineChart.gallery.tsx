import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { LineChart, type LineChartPoint, type LineChartRange } from './LineChart';

const hour = 60 * 60 * 1000;
const minute = 60 * 1000;
/** The fixed end of the sample day, so the gallery and its screenshot never change. */
const end = Date.UTC(2026, 11, 25, 12, 0);
const start = end - 24 * hour;

/** Fictional mains voltage, one reading every 10 minutes for a day, with two outages and a midday sag. */
export const sampleOutages: LineChartRange[] = [
  { from: start + 5 * hour + 10 * minute, to: start + 5 * hour + 50 * minute, label: 'Outage' },
  { from: start + 17 * hour + 20 * minute, to: start + 17 * hour + 22 * minute, label: 'Outage' },
];

export const sampleVoltage: LineChartPoint[] = Array.from({ length: 24 * 6 + 1 }, (_, index) => {
  const t = start + index * 10 * minute;
  if (sampleOutages.some((range) => t >= range.from && t <= range.to)) return { t, v: null };
  const evening = Math.sin((index / (24 * 6)) * Math.PI * 2);
  const ripple = Math.sin(index * 1.7) * 1.6 + Math.cos(index * 0.6) * 1.1;
  const sag = index >= 100 && index <= 104 ? -27 : 0;
  return { t, v: Math.round((229 + evening * 6 + ripple + sag) * 10) / 10 };
});

const pad = (n: number) => String(n).padStart(2, '0');
export const formatClock = (t: number) => {
  const date = new Date(t);
  return `${pad(date.getUTCHours())}:${pad(date.getUTCMinutes())}`;
};

export default [
  defineGallery({
    name: 'LineChart',
    options: LineChart.options,
    render: () => (
      <Card>
        <LineChart
          label="Mains voltage, last 24 hours"
          points={sampleVoltage}
          unit="V"
          thresholds={[
            { value: 250, label: 'High 250 V' },
            { value: 200, label: 'Low 200 V' },
          ]}
          ranges={sampleOutages}
          formatTime={formatClock}
          startLabel="24 hours ago"
          endLabel="Now"
        />
      </Card>
    ),
    extras: [
      {
        label: 'Fixed axis, no thresholds',
        render: () => (
          <Card>
            <LineChart
              label="Mains voltage, last 24 hours"
              points={sampleVoltage}
              unit="V"
              min={180}
              max={260}
              formatTime={formatClock}
            />
          </Card>
        ),
      },
    ],
  }),
];
