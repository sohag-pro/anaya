export const tones = ['neutral', 'info', 'success', 'warning', 'critical'] as const;
export type Tone = (typeof tones)[number];
