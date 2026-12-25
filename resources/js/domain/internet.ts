import type { DotTone } from '@anaya/ui';

export type DeviceStatus = 'new' | 'known' | 'blocked';
export type DeviceFilter = 'all' | DeviceStatus;
export type UplinkState = 'active' | 'standby' | 'down' | 'unknown';

export interface Device {
  id: number;
  name: string;
  label: string | null;
  host: string | null;
  vendor: string | null;
  ip: string | null;
  mac: string;
  port: string | null;
  status: DeviceStatus;
  online: boolean;
  firstSeenAt: string;
  lastSeenAt: string;
  speedDownKbps: number | null;
  speedUpKbps: number | null;
}

export interface SpeedTest {
  id: number;
  link: string | null;
  testedAt: string;
  trigger: 'auto' | 'manual';
  down: number | null;
  up: number | null;
  ping: number | null;
  jitter: number | null;
  error: string | null;
}

export interface Uplink {
  link: string;
  state: UplinkState;
  checkedAt: string;
  interface: string | null;
  routeEnabled: boolean;
  rtt: number | null;
  loss: number | null;
  downSince: string | null;
  reason: string | null;
  uptime24h: number | null;
  lastSpeed: SpeedTest | null;
}

export interface UplinkWindow {
  label: string;
  pct: number | null;
  outages: number;
  downSeconds: number;
}

export interface UplinkDay {
  date: string;
  pct: number | null;
  outages: number;
}

export interface Outage {
  id: number;
  link: string;
  startedAt: string;
  endedAt: string | null;
  durationSeconds: number | null;
  reason: string | null;
  alerted: boolean;
}

export interface UplinkDetail {
  link: string;
  windows: UplinkWindow[];
  days: UplinkDay[];
  outages: Outage[];
}

export const statusLabel: Record<DeviceStatus, string> = { new: 'New', known: 'Allowed', blocked: 'Blocked' };

export const uplinkTone: Record<UplinkState, DotTone> = {
  active: 'success',
  standby: 'info',
  down: 'critical',
  unknown: 'neutral',
};

export const uplinkLabel: Record<UplinkState, string> = {
  active: 'Active',
  standby: 'Standby',
  down: 'Down',
  unknown: 'Not checked lately',
};

/** Matches a device by name, what it calls itself, maker, MAC or address. */
export function matchesDevice(device: Device, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return [device.name, device.host, device.vendor, device.mac, device.ip]
    .filter((value): value is string => Boolean(value))
    .some((value) => value.toLowerCase().includes(needle));
}

export function filterDevices(devices: Device[], filter: DeviceFilter, query: string): Device[] {
  return devices.filter((device) => (filter === 'all' || device.status === filter) && matchesDevice(device, query));
}

/** "5 Mbps" for an even cap, "5 down, 2 up Mbps" otherwise, or null when uncapped. */
export function speedCap(device: Pick<Device, 'speedDownKbps' | 'speedUpKbps'>): string | null {
  const { speedDownKbps: down, speedUpKbps: up } = device;
  if (down === null || up === null) return null;
  const mbps = (kbps: number) => Number((kbps / 1024).toFixed(2));
  return down === up ? `${mbps(down)} Mbps` : `${mbps(down)} down, ${mbps(up)} up Mbps`;
}

/** The DayStrip tone for one day of an uplink. */
export function uplinkDayTone(day: UplinkDay): 'success' | 'warning' | 'critical' | 'none' {
  if (day.pct === null) return 'none';
  if (day.pct >= 99.9 && day.outages === 0) return 'success';
  if (day.pct >= 99) return 'warning';
  return 'critical';
}

/** "95.2 down, 40.1 up" in megabits a second. */
export function speedLine(test: Pick<SpeedTest, 'down' | 'up'>): string | null {
  if (test.down === null || test.up === null) return null;
  return `${Number(test.down.toFixed(1))} down, ${Number(test.up.toFixed(1))} up`;
}
