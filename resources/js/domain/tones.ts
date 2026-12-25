import type { DotTone } from '@anaya/ui';

/** Service and device status (design doc §8.3): up is success, degraded a warning, down critical. */
export type ServiceState = 'online' | 'degraded' | 'offline' | 'paused';

export const serviceTone: Record<ServiceState, DotTone> = {
  online: 'success',
  degraded: 'warning',
  offline: 'critical',
  paused: 'neutral',
};

export const serviceLabel: Record<ServiceState, string> = {
  online: 'Up',
  degraded: 'Degraded',
  offline: 'Down',
  paused: 'Paused',
};
