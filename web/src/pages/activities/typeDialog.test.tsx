import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ActivityTypeInfo } from '../../api/generated/ActivityTypeInfo';
import type { ActivityTypesResponse } from '../../api/generated';
import { activityTitle, parseType, typeChips } from './format';
import { glyphKey } from './SportDisc';
import { fold, searchTypes, TypeControl, type TypeTarget } from './TypeDialog';

const t = (key: string, label: string, group: string, kind: string, aliases: string[] = []): ActivityTypeInfo => ({ key, label, group, kind, aliases });

const CATALOGUE: ActivityTypesResponse = {
  groups: [
    { key: 'running', label: 'Running' },
    { key: 'racket', label: 'Racket sports' },
    { key: 'outdoor', label: 'Outdoor' },
  ],
  types: [
    t('run', 'Running', 'running', 'run', ['løb']),
    t('trail_running', 'Trail running', 'running', 'run', ['trailløb']),
    t('padel', 'Padel', 'racket', 'other'),
    t('tennis', 'Tennis', 'racket', 'other'),
    t('golf', 'Golf', 'outdoor', 'other', ['golfrunde']),
    t('mountain_biking', 'Mountain biking', 'outdoor', 'cycle', ['mtb']),
  ],
  used: ['padel', 'run'],
};

const calls: { url: URL; init: RequestInit | undefined }[] = [];
beforeEach(() => {
  calls.length = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(String(input), 'http://localhost');
      calls.push({ url, init });
      if (init?.method === 'PATCH') return new Response('{}', { status: 200, headers: { 'content-type': 'application/json' } });
      return new Response(JSON.stringify(CATALOGUE), { status: 200, headers: { 'content-type': 'application/json' } });
    }),
  );
});
afterEach(() => vi.unstubAllGlobals());

const target = (over: Partial<TypeTarget> = {}): TypeTarget => ({
  id: 'abc',
  type_key: 'other',
  type_label: 'Other',
  type_from: 'watch',
  type_watch_name: null,
  type_same_watch_ok: false,
  ...over,
});

function show(a: TypeTarget) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <TypeControl a={a} />
    </QueryClientProvider>,
  );
}

const patches = () => calls.filter((c) => c.init?.method === 'PATCH');

describe('titles', () => {
  it('keep the short names of the main kinds and use the type label for everything else', () => {
    const base = { kind: 'run', sport_name: 'running' };
    expect(activityTitle({ ...base, type_key: 'running', type_label: 'Running', type_from: 'watch' })).toBe('Run');
    expect(activityTitle({ ...base, kind: 'other', type_key: 'padel', type_label: 'Padel', type_from: 'you' })).toBe('Padel');
    expect(activityTitle({ ...base, kind: 'other', type_key: 'other', type_label: 'Squash', type_from: 'name' })).toBe('Squash');
    // An unknown sport keeps the watch's own sport name, as before the types existed.
    expect(activityTitle({ kind: 'other', sport_name: 'paddle_boarding', type_key: 'other', type_label: 'Other', type_from: 'unknown' })).toBe('Paddle boarding');
  });
});

describe('chips and filters', () => {
  it('adds a chip per used type that is not a kind, keeps Other last, and never lists the health snapshot', () => {
    const chips = typeChips(
      [
        { key: 'padel', label: 'Padel', group: 'racket', kind: 'other' },
        { key: 'running', label: 'Running', group: 'running', kind: 'run' },
        { key: 'trail_running', label: 'Trail running', group: 'running', kind: 'run' },
        { key: 'health_snapshot', label: 'Health snapshot', group: 'other', kind: 'other' },
      ],
      'all',
    );
    expect(chips.map((c) => c.value)).toEqual(['all', 'run', 'strength', 'walk', 'hike', 'cycle', 'swim', 'training', 'padel', 'other']);
    expect(chips.find((c) => c.value === 'padel')?.group).toBe('racket');
  });
  it('shows the chip of a type in the address even when nothing has it', () => {
    expect(typeChips([], 'golf').map((c) => c.value)).toContain('golf');
  });
  it('takes a kind or a known type key from the address, and nothing else', () => {
    expect(parseType('padel', ['padel'])).toBe('padel');
    expect(parseType('padel')).toBe('all');
    expect(parseType('cycle')).toBe('cycle');
  });
  it('gives every type group an icon', () => {
    for (const g of ['gym', 'racket', 'team', 'water', 'diving', 'winter', 'combat', 'climbing', 'outdoor', 'motor', 'air', 'wheelchair', 'mind', 'games']) {
      expect(glyphKey('other', g)).toBe(g);
    }
    expect(glyphKey('run', 'running')).toBe('run');
    expect(glyphKey('other', 'cycling')).toBe('cycle');
    expect(glyphKey('other', 'nonsense')).toBe('other');
  });
});

describe('search', () => {
  it('ignores case and accents, reads Danish names, and puts the label before an alias', () => {
    expect(fold('Løb')).toBe('lob');
    expect(searchTypes(CATALOGUE.types, 'LØB').map((x) => x.key)[0]).toBe('run');
    expect(searchTypes(CATALOGUE.types, 'golf runde').map((x) => x.key)).toEqual(['golf']);
    expect(searchTypes(CATALOGUE.types, 'mountain bik').map((x) => x.key)).toEqual(['mountain_biking']);
    expect(searchTypes(CATALOGUE.types, 'running').map((x) => x.key)).toEqual(['run', 'trail_running']);
    expect(searchTypes(CATALOGUE.types, 'zzz')).toEqual([]);
  });
});

describe('Change type', () => {
  it('lists used types first, keeps the groups collapsed, and finds a type by search', async () => {
    const user = userEvent.setup();
    show(target());
    await user.click(screen.getByRole('button', { name: /Change type/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Change type' });
    const used = await within(dialog).findByRole('region', { name: 'Used before' });
    expect(within(used).getAllByRole('radio').map((r) => (r as HTMLInputElement).value)).toEqual(['padel', 'run']);
    const head = within(dialog).getByRole('button', { name: /Racket sports/ });
    expect(head).toHaveAttribute('aria-expanded', 'false');
    expect(within(dialog).queryByRole('radio', { name: 'Tennis' })).not.toBeInTheDocument();
    await user.click(head);
    expect(head).toHaveAttribute('aria-expanded', 'true');
    expect(within(dialog).getByRole('radio', { name: 'Tennis' })).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText('Search types'), 'trailløb');
    expect(within(dialog).getAllByRole('radio').map((r) => (r as HTMLInputElement).value)).toEqual(['trail_running']);
  });

  it('saves the chosen type for this activity alone when no watch name can stand for the rest', async () => {
    const user = userEvent.setup();
    show(target());
    await user.click(screen.getByRole('button', { name: /Change type/ }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).queryByRole('checkbox')).not.toBeInTheDocument();
    expect(within(dialog).getByRole('button', { name: 'Save' })).toBeDisabled();
    await user.click(await within(dialog).findByRole('radio', { name: 'Padel' }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(patches()).toHaveLength(1));
    expect(patches()[0]!.url.pathname).toBe('/api/activities/abc/type');
    expect(JSON.parse(String(patches()[0]!.init?.body))).toEqual({ type: 'padel', same_watch_activity: false });
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  it('leaves the checkbox off for an activity Nimrag knows, so one run never changes them all', async () => {
    const user = userEvent.setup();
    show(target({ type_key: 'running', type_label: 'Running', type_from: 'watch', type_watch_name: 'Run', type_same_watch_ok: true }));
    await user.click(screen.getByRole('button', { name: /Change type/ }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('checkbox', { name: /recorded as “Run” on the watch/ })).not.toBeChecked();
    await user.click(await within(dialog).findByRole('radio', { name: 'Padel' }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(patches()).toHaveLength(1));
    expect(JSON.parse(String(patches()[0]!.init?.body))).toEqual({ type: 'padel', same_watch_activity: false });
  });

  it('offers the watch-name checkbox checked for a name Nimrag does not know, and sends it as the rule flag', async () => {
    const user = userEvent.setup();
    show(target({ type_key: 'other', type_label: 'Squash', type_from: 'name', type_watch_name: 'Squash', type_same_watch_ok: true }));
    await user.click(screen.getByRole('button', { name: /Change type/ }));
    const dialog = await screen.findByRole('dialog');
    const box = within(dialog).getByRole('checkbox', { name: /recorded as “Squash” on the watch/ });
    expect(box).toBeChecked();
    await user.click(await within(dialog).findByRole('button', { name: /Racket sports/ }));
    await user.click(within(dialog).getByRole('radio', { name: 'Tennis' }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(patches()).toHaveLength(1));
    expect(JSON.parse(String(patches()[0]!.init?.body))).toEqual({ type: 'tennis', same_watch_activity: true });
  });

  it('can be undone: "Use the watch\'s type" sends null, with the rule flag for a rule', async () => {
    const user = userEvent.setup();
    show(target({ type_key: 'padel', type_label: 'Padel', type_from: 'rule', type_watch_name: 'Squash', type_same_watch_ok: true }));
    await user.click(screen.getByRole('button', { name: /Change type/ }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: /Use the watch.s type/ }));
    await waitFor(() => expect(patches()).toHaveLength(1));
    expect(JSON.parse(String(patches()[0]!.init?.body))).toEqual({ type: null, same_watch_activity: true });
  });

  it('has no undo for a type that comes from the watch, and closes on Escape', async () => {
    const user = userEvent.setup();
    show(target({ type_key: 'run', type_label: 'Running' }));
    await user.click(screen.getByRole('button', { name: /Change type/ }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).queryByRole('button', { name: /Use the watch.s type/ })).not.toBeInTheDocument();
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(patches()).toHaveLength(0);
  });

  it('says so when Nimrag does not know the sport, and offers "Choose type"', () => {
    show(target({ type_from: 'unknown' }));
    expect(screen.getByText('Nimrag does not know this sport yet.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Choose type/ })).toBeInTheDocument();
  });
});
