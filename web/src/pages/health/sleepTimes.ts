// The clock maths of the "Sleep times" chart: one bar per night from bedtime to wake time on an axis
// that runs from evening (top) to morning (bottom). Pure, so it is tested without a page.

import type { SleepBucket } from '../../api/generated/SleepBucket';
import type { SleepHistory } from '../../api/generated/SleepHistory';
import { fmtDayLong } from '../../lib/dates';

const DAY = 24 * 60;
/** The axis counts minutes from 12:00 (noon) of the evening a night begins, so a night is one run of minutes. */
const NOON = 12 * 60;

/** Minutes after local midnight of an RFC 3339 time ("2026-11-18T23:10:00+01:00" is 1390), read as written (the user's zone). */
export function clockMinutes(rfc: string | null | undefined): number | null {
  const m = rfc ? /T(\d{2}):(\d{2})/.exec(rfc) : null;
  return m ? Number(m[1]) * 60 + Number(m[2]) : null;
}

/** "HH:MM" to minutes after midnight. */
export function parseHhmm(text: string | null | undefined): number | null {
  const m = text ? /^(\d{2}):(\d{2})$/.exec(text) : null;
  return m ? Number(m[1]) * 60 + Number(m[2]) : null;
}

/** Minutes after local midnight as "HH:MM" (also past 24 h: 1500 is 01:00). */
export function hhmm(minutes: number): string {
  const t = ((Math.round(minutes) % DAY) + DAY) % DAY;
  return `${String(Math.floor(t / 60)).padStart(2, '0')}:${String(t % 60).padStart(2, '0')}`;
}

/** A clock time on the evening-to-morning axis: minutes since the noon before. */
export const sinceNoon = (clock: number): number => (((clock - NOON) % DAY) + DAY) % DAY;

export interface NightBar {
  /** Index of the bucket (the slot on the x axis). */
  slot: number;
  /** The night's date: the morning it ends on. */
  date: string;
  /** On the axis, minutes since noon; `wake` is always after `bed`. */
  bed: number;
  wake: number;
}

/** The nights of a day-grouped history that have both times. */
export function nightBars(buckets: readonly SleepBucket[]): NightBar[] {
  const out: NightBar[] = [];
  buckets.forEach((b, slot) => {
    const bedClock = clockMinutes(b.bed_at);
    const wakeClock = clockMinutes(b.wake_at);
    if (bedClock === null || wakeClock === null) return;
    const bed = sinceNoon(bedClock);
    let wake = sinceNoon(wakeClock);
    if (wake <= bed) wake += DAY;
    out.push({ slot, date: b.from, bed, wake });
  });
  return out;
}

export interface TimesAxis {
  /** Axis ends, minutes since noon: 20:00 (480) to 12:00 (1440) unless a night falls outside. */
  top: number;
  bottom: number;
  /** Where the labelled grid lines are. */
  ticks: number[];
}

export function timesAxis(bars: readonly NightBar[], extra: readonly number[] = []): TimesAxis {
  const values = [...bars.flatMap((b) => [b.bed, b.wake]), ...extra];
  const top = Math.min(8 * 60, Math.floor(Math.min(...values, 8 * 60) / 60) * 60);
  const bottom = Math.max(24 * 60, Math.ceil(Math.max(...values, 24 * 60) / 60) * 60);
  const step = bottom - top > 16 * 60 ? 4 * 60 : 2 * 60;
  const ticks: number[] = [];
  for (let m = top; m <= bottom; m += step) ticks.push(m);
  return { top, bottom, ticks };
}

/** The label of an axis value: minutes since noon back to a clock time. */
export const axisLabel = (m: number): string => hhmm(m + NOON);

/** What the chart says in words. */
export function timesSummary(h: Pick<SleepHistory, 'stats'>, bars: readonly NightBar[]): string {
  if (bars.length === 0) return 'No bed and wake times in this period.';
  const names = bars.length <= 7 ? bars.map((b) => `${fmtDayLong(b.date)} ${axisLabel(b.bed)} to ${axisLabel(b.wake)}`).join(', ') : `${bars.length} nights`;
  const avg = h.stats.avg_bedtime && h.stats.avg_wake ? ` Average bedtime ${h.stats.avg_bedtime}, average wake time ${h.stats.avg_wake}.` : '';
  return `Sleep times: ${names}.${avg}`;
}

/** The 4-week period that ends on the last day of a month bucket (never after today). */
export function monthHref(b: Pick<SleepBucket, 'to'>, today: string): string {
  return b.to < today ? `/sleep?range=4w&end=${b.to}` : '/sleep?range=4w';
}

export const nightHref = (date: string): string => `/sleep/${date}`;

/** A bucket's link by group: a night opens that night, a month the 4w period that ends with it. */
export function bucketHref(b: Pick<SleepBucket, 'from' | 'to'>, group: string, today: string): string | null {
  if (group === 'day') return nightHref(b.from);
  if (group === 'month') return monthHref(b, today);
  return null;
}
