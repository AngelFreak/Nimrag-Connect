// Pure mapping from GET /api/watch/battery to what the Watch battery page draws. Missing figures
// stay null (shown as "unavailable"), never 0. The server sends positive drain figures; the page
// writes them with a minus sign ("-5 % a day").

import type { BatteryResponse } from '../../api/generated/BatteryResponse';
import type { XLabel } from '../../components';
import { addDays, fmtMonthDay } from '../../lib/dates';
import { fmtInt, isMissing, type Maybe } from '../../lib/format';

const HOUR = 3600;
const DAY = 24 * HOUR;
/** A gap between two readings longer than this is drawn as a break in the line. */
export const BREAK_AFTER_S = 3 * HOUR;
/** Fewer points than this and the page says readings are only starting. */
export const MIN_POINTS = 2;

/** The "+01:00" of an RFC 3339 time; "Z" when there is none. */
export function zoneOffset(iso: Maybe<string>): string {
  const m = iso ? /([+-]\d{2}:\d{2}|Z)$/.exec(iso) : null;
  return m ? (m[1] as string) : 'Z';
}

/** Unix seconds of local midnight of `day` in the zone with this offset. */
export function dayStart(day: string, offset: string): number {
  return Date.parse(`${day}T00:00:00${offset}`) / 1000;
}

const hh = (n: number) => String(n).padStart(2, '0');

export interface BatteryChart {
  x: number[];
  y: (number | null)[];
  shades: [number, number][];
  xRange: [number, number];
  xLabels: XLabel[];
  /** Points with a level. */
  count: number;
}

/** Day offsets that get a label: every day up to a week, else four evenly spaced ones. */
function labelDays(count: number): number[] {
  if (count <= 7) return Array.from({ length: count }, (_, i) => i);
  return [0, 1, 2, 3].map((i) => Math.round((i * (count - 1)) / 3));
}

export function batteryChart(data: Pick<BatteryResponse, 'from' | 'to' | 'points' | 'activities'>): BatteryChart {
  const offset = zoneOffset(data.points[0]?.ts ?? data.activities[0]?.start);
  const start = dayStart(data.from, offset);
  const end = dayStart(addDays(data.to, 1), offset);
  const days = Math.max(1, Math.round((end - start) / DAY));

  const x: number[] = [];
  const y: (number | null)[] = [];
  let prev: number | null = null;
  for (const p of data.points) {
    const t = Date.parse(p.ts) / 1000;
    if (Number.isNaN(t)) continue;
    if (prev !== null && t - prev > BREAK_AFTER_S) {
      // A null in the middle of the gap breaks the line: there is no reading to draw through.
      x.push(prev + (t - prev) / 2);
      y.push(null);
    }
    x.push(t);
    y.push(p.percent);
    prev = t;
  }
  const shades = data.activities
    .map((a): [number, number] => [Date.parse(a.start) / 1000, Date.parse(a.end) / 1000])
    .filter(([a, b]) => Number.isFinite(a) && Number.isFinite(b) && b > a);

  const xLabels: XLabel[] =
    days === 1
      ? [0, 6, 12, 18].map((h) => ({ value: start + h * HOUR, text: `${hh(h)}:00` }))
      : labelDays(days).map((i) => ({ value: start + i * DAY, text: fmtMonthDay(addDays(data.from, i)) }));
  return { x, y, shades, xRange: [start, end], xLabels, count: data.points.length };
}

/** "54 %", or null. */
export function fmtPercent(value: Maybe<number>): string | null {
  const n = fmtInt(value);
  return n === null ? null : `${n} %`;
}

/** "-5 % a day" for a drain figure the server sent as a positive number; null when missing. */
export function fmtDrain(value: Maybe<number>, per: 'day' | 'hour'): string | null {
  if (isMissing(value)) return null;
  const n = Math.round(value * 10) / 10;
  const text = Number.isInteger(n) ? String(n) : n.toFixed(1);
  return `${n === 0 ? '0' : `−${text}`} % ${per === 'day' ? 'a day' : 'an hour'}`;
}

/** What the chart shows, in words, for screen readers. */
export function batterySummary(data: Pick<BatteryResponse, 'points' | 'activities' | 'stats'>): string {
  const n = data.points.length;
  if (n === 0) return 'No battery readings in this period yet.';
  const levels = data.points.map((p) => p.percent);
  const lo = Math.min(...levels);
  const hi = Math.max(...levels);
  const acts = data.activities.length;
  return `${n} battery reading${n === 1 ? '' : 's'}, from ${fmtInt(lo)} to ${fmtInt(hi)} percent. ${acts} activit${acts === 1 ? 'y' : 'ies'} shaded.`;
}

export const TOO_FEW = 'Battery readings start with the next syncs.';

/** The "Battery · 54 % · -5 % a day" value of the Watch page row. */
export function batteryRowValue(latest: Maybe<number>, perDay: Maybe<number>): string | null {
  const level = fmtPercent(latest);
  if (level === null) return null;
  const drain = fmtDrain(perDay, 'day');
  return drain ? `${level} · ${drain}` : level;
}
