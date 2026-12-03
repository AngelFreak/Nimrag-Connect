import { Link } from 'react-router-dom';
import type { SleepHistory } from '../../api/generated/SleepHistory';
import { Card, CardHeader, PlotFrame, PlotXLabels, StatStrip, StatTile, type PlotTick } from '../../components';
import { fmtDay, fmtDayLong, fmtMonthDay } from '../../lib/dates';
import { fmtInt } from '../../lib/format';
import { useIsDesktop } from '../../lib/hooks';
import { fmtSeconds } from './model';
import { FactorList, FactorRow, StatsSection } from './desktop';
import { bucketName } from './ranges';
import { axisLabel, bucketHref, nightBars, nightHref, parseHhmm, sinceNoon, timesAxis, timesSummary } from './sleepTimes';

// The two things the Sleep range view adds for single nights: the "Sleep times" chart (a bar per night
// from bedtime to wake time) and the list of the period's nights (months for 1y), each row one link.

const W = 320;

/** The chart: evening at the top, morning at the bottom, a solid line at the average bedtime, a dashed one at the average wake time. */
export function SleepTimesChart({ data, height }: { data: SleepHistory; height: number }) {
  const bars = nightBars(data.buckets);
  const avgBed = parseHhmm(data.stats.avg_bedtime);
  const avgWake = parseHhmm(data.stats.avg_wake);
  const bedLine = avgBed === null ? null : sinceNoon(avgBed);
  // A wake line earlier than the bedtime line is on the morning side of the axis.
  const wakeLine = avgWake === null ? null : sinceNoon(avgWake) + (bedLine !== null && sinceNoon(avgWake) <= bedLine ? 24 * 60 : 0);
  const axis = timesAxis(bars, [bedLine, wakeLine].filter((v): v is number => v !== null));
  const span = axis.bottom - axis.top;
  const at = (m: number) => (m - axis.top) / span;
  const ticks: PlotTick[] = axis.ticks.map((m) => ({ label: axisLabel(m), at: at(m) }));
  const slots = data.buckets.length;
  const slot = W / slots;
  const barW = Math.min(24, slot * 0.6);
  const summary = timesSummary(data, bars);
  const labels = slots <= 7 ? data.buckets.map((b) => fmtDay(b.from, { weekday: 'short' })) : null;
  const dateLabels = [0, 1, 2, 3].map((i) => {
    const index = Math.round((i * (slots - 1)) / 3);
    return { at: (index + 0.5) / slots, text: fmtMonthDay(data.buckets[index]?.from ?? data.from) };
  });
  const xAxis = labels ? (
    <div className="chart__axis chart__axis--bars" aria-hidden="true" style={{ display: 'grid', gridTemplateColumns: `repeat(${slots}, minmax(0, 1fr))`, textAlign: 'center' }}>
      {labels.map((t, i) => (
        <span key={`${t}-${i}`}>{t}</span>
      ))}
    </div>
  ) : (
    <PlotXLabels labels={dateLabels} />
  );
  return (
    <div className="chart">
      <PlotFrame ticks={ticks} viewW={W} viewH={height} label={summary} xAxis={xAxis}>
        {bars.map((b) => (
          <Link key={b.date} to={nightHref(b.date)} tabIndex={-1} className="bar-link" data-night={b.date}>
            <rect x={b.slot * slot} y={0} width={slot} height={height} style={{ fill: 'transparent' }} />
            <rect x={b.slot * slot + (slot - barW) / 2} y={at(b.bed) * height} width={barW} height={Math.max(2, (at(b.wake) - at(b.bed)) * height)} rx={4} style={{ fill: 'var(--sleep)' }} />
          </Link>
        ))}
        {bedLine === null ? null : <line x1={0} x2={W} y1={at(bedLine) * height} y2={at(bedLine) * height} strokeWidth={1.5} vectorEffect="non-scaling-stroke" style={{ stroke: 'var(--text)' }} pointerEvents="none" />}
        {wakeLine === null ? null : <line x1={0} x2={W} y1={at(wakeLine) * height} y2={at(wakeLine) * height} strokeWidth={1.5} strokeDasharray="5 4" vectorEffect="non-scaling-stroke" style={{ stroke: 'var(--text)' }} pointerEvents="none" />}
      </PlotFrame>
    </div>
  );
}

function AvgFigures({ data }: { data: SleepHistory }) {
  const desktop = useIsDesktop();
  const bed = data.stats.avg_bedtime;
  const wake = data.stats.avg_wake;
  if (desktop) {
    return (
      <StatStrip
        items={[
          { key: 'bed', label: 'Avg bedtime', value: bed },
          { key: 'wake', label: 'Avg wake time', value: wake },
        ]}
      />
    );
  }
  return (
    <div className="stat-pair">
      <StatTile size="sm" label="Avg bedtime" value={bed} tone="sleep" />
      <StatTile size="sm" label="Avg wake time" value={wake} tone="sleep" />
    </div>
  );
}

/** "Sleep times": for the day-grouped ranges (7d, 4w). */
export function SleepTimesCard({ data }: { data: SleepHistory }) {
  const desktop = useIsDesktop();
  const bars = nightBars(data.buckets);
  if (data.group !== 'day' || bars.length === 0) return null;
  const chart = (
    <>
      <SleepTimesChart data={data} height={desktop ? 240 : 170} />
      <p className="stat__sub">Solid line: average bedtime. Dashed line: average wake time.</p>
      <AvgFigures data={data} />
    </>
  );
  if (desktop) return <StatsSection title="Sleep Times">{chart}</StatsSection>;
  return (
    <Card padding="lg">
      <CardHeader title="Sleep times" tone="muted" />
      {chart}
    </Card>
  );
}

/** The period's nights, newest first (months for 1y), each row one link. Nights without data are not listed. */
export function NightList({ data }: { data: SleepHistory }) {
  const desktop = useIsDesktop();
  const month = data.group === 'month';
  const rows = data.buckets.filter((b) => b.nights > 0).reverse();
  if (rows.length === 0) return null;
  const list = (
    <FactorList grid={desktop} tight={!desktop} label={month ? 'Sleep by month, newest first' : 'Sleep by night, newest first'}>
      {rows.map((b) => {
        const to = bucketHref(b, data.group, data.today);
        const asleep = fmtSeconds(b.avg_duration_s);
        const score = fmtInt(b.avg_score);
        const sub = month ? `${b.nights} night${b.nights === 1 ? '' : 's'}${asleep ? ` · average ${asleep} asleep` : ''}` : asleep ? `${asleep} asleep` : undefined;
        return <FactorRow key={b.from} {...(to ? { to } : {})} name={month ? bucketName(b, 'month') : fmtDayLong(b.from)} {...(sub ? { sub } : {})} {...(score ? { rating: `Score ${score}` } : {})} />;
      })}
    </FactorList>
  );
  if (desktop) return <StatsSection title={month ? 'Month by month' : 'Night by night'}>{list}</StatsSection>;
  return (
    <section className="night-list">
      <h2 className="section-label">{month ? 'Months' : 'Nights'}</h2>
      {list}
    </section>
  );
}
