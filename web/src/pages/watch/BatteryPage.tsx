import type { BatteryResponse } from '../../api/generated/BatteryResponse';
import { Card, CardHeader, EmptyState, Legend, PageHeader, PeriodToolbar, SampleDataChip, SeriesChart, StatStrip, StatTile, TopBar, rangeLabel, type LegendItem } from '../../components';
import { useIsDesktop, usePageTitle } from '../../lib/hooks';
import { fmtAgo } from './format';
import { StatsSection } from '../health/desktop';
import { CardSkeleton, ChartSummary, LoadError } from '../health/parts';
import { PeriodNav, RangeBar, usePeriod, type PeriodOption } from '../health/period';
import { batteryChart, batterySummary, fmtDrain, fmtPercent, MIN_POINTS, TOO_FEW } from './battery';
import { useBattery } from './queries';

// The Watch battery page (/devices/battery): the level the phone read at each sync, plus the readings
// inside activity files, over 1 day, 7 days or 4 weeks, with the activities shaded. Everything comes
// from GET /api/watch/battery; the drain figures are worked out by the server.

const OPTIONS = [
  { value: '1d', label: '1d', days: 1 },
  { value: '7d', label: '7d', days: 7 },
  { value: '4w', label: '4w', days: 28 },
] as const satisfies readonly PeriodOption<string>[];
type Key = (typeof OPTIONS)[number]['value'];

export function BatteryPage() {
  usePageTitle('Watch battery');
  const period = usePeriod<Key>(OPTIONS, '7d');
  const single = period.option.value === '1d';
  const q = useBattery(period.from, period.to);
  const desktop = useIsDesktop();
  return (
    <>
      {desktop ? (
        <PageHeader title="Watch battery" actions={<SampleDataChip sample={q.data?.sample} />}>
          <PeriodToolbar
            from={period.from}
            to={period.to}
            atToday={period.atToday}
            onStep={period.step}
            unit={single ? 'day' : 'period'}
            options={OPTIONS.map((o) => ({ value: o.value, label: rangeLabel(o.value) }))}
            value={period.option.value}
            onChange={period.setRange}
          />
        </PageHeader>
      ) : (
        <>
          <TopBar variant="back" backTo="/devices" backLabel="Back to Watch" title="Watch battery" aside={<SampleDataChip sample={q.data?.sample} />} />
          <RangeBar label="Period" options={OPTIONS} value={period.option.value} onChange={period.setRange} />
        </>
      )}
      <div className="page" style={{ paddingTop: 0 }} aria-busy={q.isPending}>
        {desktop ? null : <PeriodNav from={period.from} to={period.to} atToday={period.atToday} onStep={period.step} unit={single ? 'day' : 'period'} />}
        {q.isPending ? (
          <>
            <CardSkeleton lines={4} height={20} />
            <CardSkeleton lines={2} height={20} />
          </>
        ) : q.isError && !q.data ? (
          <LoadError what="the watch battery" error={q.error} onRetry={() => void q.refetch()} />
        ) : q.data ? (
          <div className="page-stack" style={{ opacity: q.isPlaceholderData ? 0.7 : 1 }}>
            <Body data={q.data} />
          </div>
        ) : null}
      </div>
    </>
  );
}

function Body({ data }: { data: BatteryResponse }) {
  const desktop = useIsDesktop();
  const chart = batteryChart(data);
  const summary = batterySummary(data);
  const tooFew = data.points.length < MIN_POINTS;
  const items: LegendItem[] = [
    { key: 'level', label: 'Battery level', color: 'var(--energy)', shape: 'line' },
    { key: 'activity', label: 'Activity', color: 'var(--band)', outlined: true },
  ];
  const latest = data.stats.latest;
  const level = fmtPercent(latest?.percent);
  const between = fmtDrain(data.stats.per_day_between_activities, 'day');
  const during = fmtDrain(data.stats.per_hour_in_activities, 'hour');
  const ago = fmtAgo(latest?.ts);
  const figures = [
    { key: 'latest', label: 'Latest', value: level, sub: ago ?? undefined },
    { key: 'between', label: 'Between activities', value: between ?? '–', sub: between ? undefined : 'Needs more readings' },
    { key: 'during', label: 'During activities', value: during ?? '–', sub: during ? undefined : 'Needs more readings' },
  ];
  const plot = (
    <>
      {tooFew ? (
        <EmptyState title="No battery curve yet">{TOO_FEW}</EmptyState>
      ) : (
        <SeriesChart
          label="Watch battery level"
          summary={summary}
          x={chart.x}
          series={[{ label: 'Battery level', color: 'energy', data: chart.y, width: 1.5, points: chart.count <= 150 }]}
          time
          yRange={[0, 100]}
          xRange={chart.xRange}
          xLabels={chart.xLabels}
          shades={chart.shades}
          yUnit="int"
          height={desktop ? 240 : 150}
        />
      )}
      <ChartSummary hidden={!tooFew}>{summary}</ChartSummary>
      <Legend items={items} />
    </>
  );

  if (desktop) {
    return (
      <div className="stats-stack">
        <StatsSection title="Battery level" aside={level ?? undefined}>
          {plot}
          <StatStrip items={figures.map((f) => ({ key: f.key, label: f.label, value: f.value }))} />
        </StatsSection>
        {tooFew ? null : <p className="stat__sub">Drain figures leave out charging, and need about half a day of readings between activities.</p>}
      </div>
    );
  }
  return (
    <>
      <Card padding="lg">
        <CardHeader title="Battery level" tone="muted" aside={level ?? undefined} />
        {plot}
      </Card>
      <div className="stat-trio">
        {figures.map((f) => (
          <StatTile key={f.key} size="sm" label={f.label} value={f.value} hideWhenMissing={false} {...(f.sub ? { sub: f.sub } : {})} />
        ))}
      </div>
    </>
  );
}
