import { Link } from 'react-router-dom';
import type { Today, TodayActivity } from '../../api/generated';
import { Card } from '../../components';
import { activityTitle, fmtDistance, listStats } from '../activities/format';
import { activityHref } from '../activities/ActivityRows';
import { SportDisc } from '../activities/SportDisc';

/** Most cards shown; the rest collapse into an "N more today" link. */
const SHOWN = 3;

/** The main figure and the small line under it, from the same formatters as the activity list. */
export function stripFigures(a: TodayActivity['activity']): { main: string | null; line: string | null } {
  const stats = listStats(a);
  const stat = (label: string): string | null => stats.find((s) => s.label === label)?.value ?? null;
  const time = stat('Time');
  const distance = fmtDistance(a.distance_m);
  let more: (string | null)[];
  switch (a.kind) {
    case 'run':
    case 'walk':
    case 'hike':
      more = [stat('Avg pace')];
      break;
    case 'cycle':
      more = [stat('Avg speed')];
      break;
    case 'strength':
      more = [a.sets === null ? null : `${a.sets} ${a.sets === 1 ? 'set' : 'sets'}`, stat('Volume')];
      break;
    default:
      more = [stat('Calories')];
  }
  // A strength session has no distance: its main figure is the time, and the line carries sets and volume.
  const strength = a.kind === 'strength';
  const main = strength ? time : (distance ?? time);
  const parts = strength ? more : [distance === null ? null : time, ...more];
  const line = parts.filter((p): p is string => p !== null).join(' · ');
  return { main, line: line === '' ? null : line };
}

/** The route as a small shape: points in 0..1 already, y down. Decorative. */
function Outline({ points }: { points: readonly (readonly number[])[] }) {
  const last = points[points.length - 1]!;
  return (
    <svg className="tact__outline" viewBox="0 0 1 1" preserveAspectRatio="xMidYMid meet" aria-hidden="true" focusable="false">
      <polyline points={points.map((p) => `${p[0]},${p[1]}`).join(' ')} fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
      <circle cx={last[0]} cy={last[1]} r="0.035" fill="currentColor" />
    </svg>
  );
}

function ActivityCard({ item }: { item: TodayActivity }) {
  const a = item.activity;
  const { main, line } = stripFigures(a);
  return (
    <li>
      <Link to={activityHref(a)} className="tact__link">
        <Card as="div" padding="sm" row className="tact__card">
          <SportDisc kind={a.kind} group={a.type_group} size={44} />
          <span className="tact__text">
            <span className="tact__title">{activityTitle(a)}</span>
            {main ? <span className="tact__main">{main}</span> : null}
            {line ? <span className="tact__line">{line}</span> : null}
          </span>
          {item.outline && item.outline.length >= 2 ? <Outline points={item.outline} /> : null}
        </Card>
      </Link>
    </li>
  );
}

/** A strip of today's activities at the top of Today. Nothing at all when there are none. */
export function TodayActivities({ today }: { today: Today }) {
  const items = today.today_activities;
  if (items.length === 0) return null;
  const more = items.length - SHOWN;
  return (
    <section className="today-section" aria-labelledby="today-activities-title">
      <h2 className="section-label" id="today-activities-title">
        Today&rsquo;s activities
      </h2>
      <ul className="tact" aria-label="Today's activities">
        {items.slice(0, SHOWN).map((item) => (
          <ActivityCard key={item.activity.id} item={item} />
        ))}
      </ul>
      {more > 0 ? (
        <Link to="/activities" className="tact__more">
          {more} more today
        </Link>
      ) : null}
    </section>
  );
}
