// Test fixtures: the effective-type fields the API adds to every activity item, derived from its kind.
import type { TypeFrom } from '../../api/generated/TypeFrom';

const LABELS: Record<string, string> = { run: 'Run', walk: 'Walk', hike: 'Hike', cycle: 'Cycle', swim: 'Swim', strength: 'Strength', training: 'Training', other: 'Other' };
const GROUPS: Record<string, string> = { run: 'running', walk: 'walking', hike: 'walking', cycle: 'cycling', swim: 'swimming', strength: 'gym', training: 'gym', other: 'other' };

/** What the server says for an activity the watch typed as `kind` (an `other` one is a sport it does not know). */
export function typeFields(kind: string): { type_key: string; type_label: string; type_group: string; type_from: TypeFrom } {
  return { type_key: kind, type_label: LABELS[kind] ?? 'Other', type_group: GROUPS[kind] ?? 'other', type_from: kind === 'other' ? 'unknown' : 'watch' };
}
