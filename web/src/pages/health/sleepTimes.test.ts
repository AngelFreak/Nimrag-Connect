import { describe, expect, it } from 'vitest';
import type { SleepBucket } from '../../api/generated/SleepBucket';
import { axisLabel, bucketHref, clockMinutes, hhmm, monthHref, nightBars, parseHhmm, sinceNoon, timesAxis } from './sleepTimes';

const bucket = (from: string, bed: string | null, wake: string | null): SleepBucket => ({
  from,
  to: from,
  nights: bed ? 1 : 0,
  avg_score: null,
  high_score: null,
  low_score: null,
  avg_duration_s: null,
  bed_at: bed,
  wake_at: wake,
});

describe('sleep times maths', () => {
  it('reads the clock as written and formats minutes', () => {
    expect(clockMinutes('2026-11-18T23:10:00+01:00')).toBe(23 * 60 + 10);
    expect(clockMinutes(null)).toBeNull();
    expect(parseHhmm('06:45')).toBe(405);
    expect(parseHhmm('6:45')).toBeNull();
    expect(hhmm(1500)).toBe('01:00');
    expect(hhmm(-30)).toBe('23:30');
  });

  it('puts a night on one run of minutes, evening before morning, also past midnight', () => {
    const bars = nightBars([bucket('2026-11-18', '2026-11-17T23:10:00+01:00', '2026-11-18T06:40:00+01:00'), bucket('2026-11-19', '2026-11-19T00:30:00+01:00', '2026-11-19T08:00:00+01:00'), bucket('2026-11-20', null, null)]);
    expect(bars).toHaveLength(2);
    expect(bars[0]).toMatchObject({ slot: 0, date: '2026-11-18', bed: sinceNoon(23 * 60 + 10), wake: sinceNoon(6 * 60 + 40) });
    expect(bars[0]!.wake).toBeGreaterThan(bars[0]!.bed);
    // 00:30 is after 23:10 on the axis.
    expect(bars[1]!.bed).toBeGreaterThan(bars[0]!.bed);
    expect(axisLabel(bars[1]!.bed)).toBe('00:30');
  });

  it('runs 20:00 to 12:00 and widens for a night outside it', () => {
    const plain = timesAxis(nightBars([bucket('2026-11-18', '2026-11-17T23:10:00+01:00', '2026-11-18T06:40:00+01:00')]));
    expect([axisLabel(plain.top), axisLabel(plain.bottom)]).toEqual(['20:00', '12:00']);
    const wide = timesAxis(nightBars([bucket('2026-11-18', '2026-11-17T18:20:00+01:00', '2026-11-18T13:10:00+01:00')]));
    expect([axisLabel(wide.top), axisLabel(wide.bottom)]).toEqual(['18:00', '14:00']);
    expect(wide.ticks[0]).toBe(wide.top);
  });

  it('links a night to its page and a month to the 4 weeks that end with it', () => {
    expect(bucketHref({ from: '2026-11-18', to: '2026-11-18' }, 'day', '2026-11-20')).toBe('/sleep/2026-11-18');
    expect(bucketHref({ from: '2026-10-01', to: '2026-10-31' }, 'month', '2026-11-20')).toBe('/sleep?range=4w&end=2026-10-31');
    expect(monthHref({ to: '2026-11-20' }, '2026-11-20')).toBe('/sleep?range=4w');
    expect(bucketHref({ from: '2026-11-16', to: '2026-11-22' }, 'week', '2026-11-20')).toBeNull();
  });
});
