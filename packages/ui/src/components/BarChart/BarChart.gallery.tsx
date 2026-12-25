import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { BarChart, type BarChartBar } from './BarChart';

const pad = (n: number) => String(n).padStart(2, '0');
// Fictional household use in kWh: quiet at night, a morning and an evening peak, one heavy hour and two hours
// the meter missed.
const use = [0.3, 0.3, 0.2, 0.2, 0.2, 0.4, 0.9, 1.4, 1.1, 0.8, 0.7, 0.6, 0.8, null, null, 0.6, 0.9, 1.3, 2.9, 1.8, 1.5, 1.1, 0.7, 0.4];

export const sampleHours: BarChartBar[] = use.map((value, hour) => {
  const when = `${pad(hour)}:00 to ${pad((hour + 1) % 24)}:00`;
  if (value === null) return { key: String(hour), value, label: `${when}: no data` };
  const kwh = `${value.toFixed(1)} kWh`;
  return value > 2.5
    ? { key: String(hour), value, tone: 'critical', label: `${when}: ${kwh}, over the hourly limit` }
    : { key: String(hour), value, label: `${when}: ${kwh}` };
});

export default [
  defineGallery({
    name: 'BarChart',
    options: BarChart.options,
    render: () => (
      <Card>
        <BarChart label="Energy use by hour, today" bars={sampleHours} startLabel="00:00" midLabel="12:00" endLabel="24:00" />
      </Card>
    ),
  }),
];
