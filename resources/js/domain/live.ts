import type { DotTone } from '@anaya/ui';
import type { LiveStatus } from '../lib/live';

export const liveTone: Record<LiveStatus, DotTone> = {
  off: 'neutral',
  connecting: 'warning',
  connected: 'success',
  reconnecting: 'warning',
  disconnected: 'critical',
  failed: 'critical',
};

export const liveLabel: Record<LiveStatus, string> = {
  off: 'Off',
  connecting: 'Connecting',
  connected: 'Connected',
  reconnecting: 'Reconnecting',
  disconnected: 'Disconnected',
  failed: 'Could not connect',
};

export const liveDetail: Record<LiveStatus, string> = {
  off: 'Pages refresh when you open them. Set ANAYA_LIVE and the Reverb keys to update them as things change.',
  connecting: 'Opening the connection to the live server.',
  connected: 'Pages update a moment after anything changes.',
  reconnecting: 'The connection dropped. Pages catch up once it is back.',
  disconnected: 'The live server is not answering. Pages still refresh when you open them.',
  failed: 'The browser could not reach the live server. Check the Reverb host and port.',
};
