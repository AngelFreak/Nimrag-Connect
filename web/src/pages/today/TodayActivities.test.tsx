import { render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { describe, expect, it } from 'vitest';
import type { ActivityListItem } from '../../api/generated/ActivityListItem';
import type { TodayActivity } from '../../api/generated';
import { typeFields } from '../activities/typeFields.testutil';
import { TodayActivities } from './TodayActivities';
import { makeToday } from './testData';

const base: ActivityListItem = {
  id: 'a1',
  kind: 'run',
  type_key: 'run', type_label: 'Run', type_group: 'running', type_from: 'watch',
  sport_name: 'running',
  sub_sport_name: null,
  start: '2026-11-19T08:00:00+00:00',
  date: '2026-11-19',
  duration_s: 2220,
  distance_m: 6400,
  avg_pace_s_per_km: 345,
  avg_hr_bpm: 152,
  max_hr_bpm: 170,
  calories_kcal: 400,
  ascent_m: 20,
  sets: null,
  volume_kg: null,
  exercises: null,
};

const RUN: TodayActivity = {
  activity: base,
  outline: [
    [0, 1],
    [0.5, 0.4],
    [1, 0],
  ],
};
const STRENGTH: TodayActivity = {
  activity: { ...base, ...typeFields('strength'), id: 'a2', kind: 'strength', sport_name: 'training', sub_sport_name: 'strength_training', duration_s: 2700, distance_m: null, avg_pace_s_per_km: null, sets: 18, volume_kg: 3600, exercises: 6 },
  outline: null,
};

function show(items: TodayActivity[]) {
  return render(
    <MemoryRouter>
      <TodayActivities today={makeToday({ today_activities: items })} />
    </MemoryRouter>,
  );
}

describe('TodayActivities', () => {
  it('renders nothing, not even a heading, when there are none', () => {
    const { container } = show([]);
    expect(container).toBeEmptyDOMElement();
  });

  it('is one link per activity with the title and the figures as its name', () => {
    show([RUN, STRENGTH]);
    expect(screen.getByRole('heading', { name: 'Today’s activities' })).toBeInTheDocument();
    const run = screen.getByRole('link', { name: /Run/ });
    expect(run).toHaveAttribute('href', '/activities/a1');
    expect(run).toHaveTextContent('6.40 km');
    expect(run).toHaveTextContent('37:00 · 5:45 /km');
    const strength = screen.getByRole('link', { name: /Strength/ });
    expect(strength).toHaveAttribute('href', '/activities/a2/strength');
    expect(strength).toHaveTextContent('45:00');
    expect(strength).toHaveTextContent('18 sets · 3,600 kg');
    expect(document.body.textContent).not.toMatch(/unavailable/i);
  });

  it('draws the outline only when there is one, and hides it from assistive tech', () => {
    show([RUN, STRENGTH]);
    const svgs = document.querySelectorAll('svg.tact__outline');
    expect(svgs).toHaveLength(1);
    expect(svgs[0]).toHaveAttribute('aria-hidden', 'true');
    expect(svgs[0]).toHaveAttribute('viewBox', '0 0 1 1');
    expect(screen.getByRole('link', { name: /Strength/ }).querySelector('.tact__outline')).toBeNull();
  });

  it('shows three and links the rest', () => {
    const five = ['a', 'b', 'c', 'd', 'e'].map((id) => ({ ...RUN, activity: { ...base, id } }));
    show(five);
    expect(screen.getAllByRole('link', { name: /Run/ })).toHaveLength(3);
    expect(screen.getByRole('link', { name: '2 more today' })).toHaveAttribute('href', '/activities');
  });
});
