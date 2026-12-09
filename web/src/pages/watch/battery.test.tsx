import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { BatteryResponse } from '../../api/generated/BatteryResponse';
import { addDays, browserToday } from '../../lib/dates';
import { batteryChart, batteryRowValue, batterySummary, fmtDrain, fmtPercent, zoneOffset } from './battery';
import { BatteryPage } from './BatteryPage';

// uPlot needs a real canvas; the page tests only care that the chart gets its name and what it was given.
vi.mock('../../components/SeriesChart', () => ({
  SeriesChart: ({ label, summary, series, shades }: { label: string; summary: string; series: { data: (number | null)[] }[]; shades?: unknown[] }) => (
    <div role="img" aria-label={label} data-points={series[0]?.data.filter((v) => v !== null).length} data-shades={shades?.length ?? 0}>
      <p className="sr-only">{summary}</p>
    </div>
  ),
}));

const TODAY = browserToday();

const point = (day: string, hhmm: string, percent: number, origin: 'sync' | 'activity' = 'sync') => ({ ts: `${day}T${hhmm}:00+01:00`, percent, origin });

function battery(over: Partial<BatteryResponse> = {}): BatteryResponse {
  return {
    sample: false,
    from: addDays(TODAY, -6),
    to: TODAY,
    today: TODAY,
    points: [],
    activities: [],
    stats: { per_day_between_activities: null, per_hour_in_activities: null, latest: null },
    ...over,
  };
}

function mockApi(routes: Record<string, unknown>) {
  const calls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      calls.push(url);
      const hit = Object.entries(routes).find(([prefix]) => url.startsWith(prefix));
      if (!hit) return new Response(JSON.stringify({ error: `no mock for ${url}` }), { status: 404, headers: { 'content-type': 'application/json' } });
      return new Response(JSON.stringify(hit[1]), { status: 200, headers: { 'content-type': 'application/json' } });
    }),
  );
  return calls;
}

function Where() {
  const loc = useLocation();
  return <output data-testid="where">{loc.pathname + loc.search}</output>;
}

function renderAt(path: string) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/devices/battery" element={<BatteryPage />} />
          <Route path="*" element={<p>elsewhere</p>} />
        </Routes>
        <Where />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('battery figures', () => {
  it('writes drain with a minus sign and says nothing for a missing figure', () => {
    expect(fmtDrain(5, 'day')).toBe('−5 % a day');
    expect(fmtDrain(4.8, 'day')).toBe('−4.8 % a day');
    expect(fmtDrain(6.04, 'hour')).toBe('−6 % an hour');
    expect(fmtDrain(0, 'day')).toBe('0 % a day');
    expect(fmtDrain(null, 'day')).toBeNull();
    expect(fmtPercent(54.4)).toBe('54 %');
    expect(fmtPercent(null)).toBeNull();
  });

  it('builds the Watch page row value from the latest level and the daily drain', () => {
    expect(batteryRowValue(54, 5)).toBe('54 % · −5 % a day');
    expect(batteryRowValue(54, null)).toBe('54 %');
    expect(batteryRowValue(null, 5)).toBeNull();
  });

  it('keeps the zone of the data, breaks the line over a long gap and maps activities to shades', () => {
    expect(zoneOffset('2026-11-19T07:42:00+01:00')).toBe('+01:00');
    expect(zoneOffset('2026-11-19T07:42:00Z')).toBe('Z');
    expect(zoneOffset(undefined)).toBe('Z');
    const c = batteryChart({
      from: '2026-11-19',
      to: '2026-11-19',
      points: [point('2026-11-19', '08:00', 90), point('2026-11-19', '08:15', 89), point('2026-11-19', '14:00', 85), point('2026-11-23', '08:00', 40)],
      activities: [{ id: 'a', kind: 'running', start: '2026-11-19T10:00:00+01:00', end: '2026-11-19T11:00:00+01:00' }],
    });
    // Hours apart are joined (readings may only come from activities); over 3 days the line breaks.
    expect(c.y).toEqual([90, 89, 85, null, 40]);
    expect(c.x).toHaveLength(5);
    expect(c.shades).toEqual([[Date.parse('2026-11-19T10:00:00+01:00') / 1000, Date.parse('2026-11-19T11:00:00+01:00') / 1000]]);
    expect(c.xRange).toEqual([Date.parse('2026-11-19T00:00:00+01:00') / 1000, Date.parse('2026-11-20T00:00:00+01:00') / 1000]);
    expect(c.xLabels.map((l) => l.text)).toEqual(['00:00', '06:00', '12:00', '18:00']);
    expect(c.count).toBe(4);
  });

  it('summarises the readings in words', () => {
    expect(batterySummary({ points: [], activities: [], stats: battery().stats })).toMatch(/No battery readings/);
    const s = batterySummary({ points: [point('2026-11-19', '08:00', 90), point('2026-11-19', '09:00', 80)], activities: [], stats: battery().stats });
    expect(s).toBe('2 battery readings, from 80 to 90 percent. 0 activities shaded.');
  });
});

describe('BatteryPage', () => {
  const d = addDays(TODAY, -1);
  const filled = battery({
    points: [point(d, '08:00', 90), point(d, '12:00', 88), point(d, '12:30', 85, 'activity'), point(d, '20:00', 80)],
    activities: [{ id: 'a'.repeat(64), kind: 'running', start: `${d}T12:00:00+01:00`, end: `${d}T13:00:00+01:00` }],
    stats: { per_day_between_activities: 5, per_hour_in_activities: 6, latest: { ts: `${d}T20:00:00+01:00`, percent: 80 } },
  });

  it('shows the chart with its activities, the latest level and both drain figures', async () => {
    const calls = mockApi({ '/api/watch/battery': filled });
    renderAt('/devices/battery');
    const chart = await screen.findByRole('img', { name: 'Watch battery level' });
    expect(chart).toHaveAttribute('data-points', '4');
    expect(chart).toHaveAttribute('data-shades', '1');
    expect(calls.filter((u) => u.startsWith('/api/watch/battery'))[0]).toBe(`/api/watch/battery?from=${addDays(TODAY, -6)}&to=${TODAY}`);
    expect(screen.getAllByText('80 %').length).toBeGreaterThan(0);
    expect(screen.getByText('−5 % a day')).toBeInTheDocument();
    expect(screen.getByText('−6 % an hour')).toBeInTheDocument();
    expect(screen.getByText('Between activities')).toBeInTheDocument();
    expect(screen.getByText('During activities')).toBeInTheDocument();
    const legend = screen.getByRole('list');
    expect(within(legend).getByText('Battery level')).toBeInTheDocument();
    expect(within(legend).getByText('Activity')).toBeInTheDocument();
  });

  it('says readings start with the next syncs when there are too few', async () => {
    mockApi({ '/api/watch/battery': battery({ points: [point(d, '08:00', 90)], stats: { per_day_between_activities: null, per_hour_in_activities: null, latest: { ts: `${d}T08:00:00+01:00`, percent: 90 } } }) });
    renderAt('/devices/battery');
    expect(await screen.findByText('Battery readings start with the next syncs.')).toBeInTheDocument();
    expect(screen.queryByRole('img', { name: 'Watch battery level' })).not.toBeInTheDocument();
    // No figure becomes a made-up zero.
    expect(screen.queryByText(/−0|0 % a/)).not.toBeInTheDocument();
  });

  it('shows no figures and the sentence for an empty period', async () => {
    mockApi({ '/api/watch/battery': battery() });
    renderAt('/devices/battery');
    expect(await screen.findByText('Battery readings start with the next syncs.')).toBeInTheDocument();
  });

  it('asks for another period when the range changes and steps back with the arrow', async () => {
    const calls = mockApi({ '/api/watch/battery': filled });
    renderAt('/devices/battery');
    await screen.findByRole('img', { name: 'Watch battery level' });
    await userEvent.click(screen.getByRole('button', { name: '4w' }));
    expect(await screen.findByTestId('where')).toHaveTextContent('/devices/battery?range=4w');
    expect(calls.some((u) => u === `/api/watch/battery?from=${addDays(TODAY, -27)}&to=${TODAY}`)).toBe(true);
    await userEvent.click(screen.getByRole('button', { name: 'Previous period' }));
    expect(calls.some((u) => u === `/api/watch/battery?from=${addDays(TODAY, -55)}&to=${addDays(TODAY, -28)}`)).toBe(true);
  });

  it('offers a retry when the server does not answer', async () => {
    mockApi({});
    renderAt('/devices/battery');
    expect(await screen.findByRole('button', { name: /try again/i })).toBeInTheDocument();
  });
});
