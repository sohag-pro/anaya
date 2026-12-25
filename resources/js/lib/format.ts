// Every date, duration, amount and percentage the interface shows goes through here, so the format
// changes in one place.

const dateFormat = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
const dateTimeFormat = new Intl.DateTimeFormat(undefined, {
  day: 'numeric',
  month: 'short',
  hour: 'numeric',
  minute: '2-digit',
});
const relativeFormat = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });

/** "25 Dec 2026". */
export function formatDate(iso: string): string {
  return dateFormat.format(new Date(iso));
}

/** "25 Dec, 14:05", in the reader's own clock style. */
export function formatDateTime(iso: string): string {
  return dateTimeFormat.format(new Date(iso));
}

const steps: [Intl.RelativeTimeFormatUnit, number][] = [
  ['second', 60],
  ['minute', 60],
  ['hour', 24],
  ['day', 30],
  ['month', 12],
  ['year', Number.POSITIVE_INFINITY],
];

/** "5 minutes ago", "yesterday", "in 3 days". Anything under a minute reads "now". */
export function formatRelative(iso: string, now: Date = new Date()): string {
  let value = (new Date(iso).getTime() - now.getTime()) / 1000;
  if (Math.abs(value) < 60) return 'now';
  for (const [unit, size] of steps) {
    if (Math.abs(value) < size) return relativeFormat.format(Math.round(value), unit);
    value /= size;
  }
  return formatDate(iso);
}

/** "9 minutes", for a countdown in whole minutes, rounded up. */
export function formatMinutes(seconds: number): string {
  const minutes = Math.max(1, Math.ceil(seconds / 60));
  return minutes === 1 ? '1 minute' : `${minutes} minutes`;
}

/** "45 s", "12 min", "3 h 5 min", "2 d 4 h": a length of time in its two largest units. */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s} s`;
  const minutes = Math.round(s / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 ? `${hours} h ${minutes % 60} min` : `${hours} h`;
  const days = Math.floor(hours / 24);
  return hours % 24 ? `${days} d ${hours % 24} h` : `${days} d`;
}

/** "99.98%", trimmed of trailing zeros: "100%", "99.9%". */
export function formatPercent(value: number, places = 2): string {
  return `${Number(value.toFixed(places))}%`;
}

const dayKeyFormats = new Map<string, Intl.DateTimeFormat>();

/** The calendar day of an instant in a timezone, as "2026-12-25", for comparing days. */
export function dayKey(date: Date, timeZone: string): string {
  let format = dayKeyFormats.get(timeZone);
  if (!format) {
    format = new Intl.DateTimeFormat('en-CA', { timeZone, year: 'numeric', month: '2-digit', day: '2-digit' });
    dayKeyFormats.set(timeZone, format);
  }
  return format.format(date);
}

/** Whole days from `from` to `to`, counted on the calendar in the timezone. */
export function daysBetween(from: Date, to: Date, timeZone: string): number {
  const utc = (key: string) => Date.parse(`${key}T00:00:00Z`);
  return Math.round((utc(dayKey(to, timeZone)) - utc(dayKey(from, timeZone))) / 86_400_000);
}

/** "Today", "Tomorrow", "Yesterday" or "Mon 28 Dec" (with the year when it differs) in the timezone. */
export function formatDay(iso: string, timeZone: string, now: Date = new Date()): string {
  const date = new Date(iso);
  const days = daysBetween(now, date, timeZone);
  if (days === 0) return 'Today';
  if (days === 1) return 'Tomorrow';
  if (days === -1) return 'Yesterday';
  const sameYear = dayKey(date, timeZone).slice(0, 4) === dayKey(now, timeZone).slice(0, 4);
  return new Intl.DateTimeFormat(undefined, {
    timeZone,
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    ...(sameYear ? {} : { year: 'numeric' }),
  }).format(date);
}

/** "Today, 14:00", "Tomorrow, 09:00", "Yesterday, 18:30" or "Mon 28 Dec, 14:00" in the timezone. */
export function formatDue(iso: string, timeZone: string, now: Date = new Date()): string {
  const date = new Date(iso);
  const time = new Intl.DateTimeFormat(undefined, { timeZone, hour: 'numeric', minute: '2-digit' }).format(date);
  return `${formatDay(iso, timeZone, now)}, ${time}`;
}

const exponents: Record<string, number> = { JPY: 0, KRW: 0, KWD: 3, BHD: 3, OMR: 3 };

/** Minor units to major units: 125050 BDT is 1250.5. */
export function toMajor(minor: number, currency = 'BDT'): number {
  return minor / 10 ** (exponents[currency] ?? 2);
}

/** "৳1,250.50", "$9.99". Whole amounts drop the decimals. */
export function formatMoney(minor: number, currency = 'BDT'): string {
  const major = toMajor(minor, currency);
  const whole = Number.isInteger(major);
  const digits = whole ? 0 : (exponents[currency] ?? 2);
  if (currency === 'BDT') {
    const number = new Intl.NumberFormat('en-IN', { minimumFractionDigits: digits, maximumFractionDigits: digits });
    return `${major < 0 ? '-' : ''}৳${number.format(Math.abs(major))}`;
  }
  return new Intl.NumberFormat(undefined, {
    style: 'currency',
    currency,
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(major);
}

/** "Friday, 25 December" in the timezone. */
export function formatLongDay(iso: string, timeZone: string): string {
  return new Intl.DateTimeFormat(undefined, { timeZone, weekday: 'long', day: 'numeric', month: 'long' }).format(
    new Date(iso),
  );
}
