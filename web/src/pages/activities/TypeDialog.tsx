import { useMemo, useState } from 'react';
import type { ActivityTypeInfo } from '../../api/generated/ActivityTypeInfo';
import type { ActivityTypesResponse } from '../../api/generated';
import { Button, Modal, PencilIcon, TextField } from '../../components';
import { errorText } from './PageStates';
import { useActivityTypes, useSetType } from './api';
import './activities.css';

/** What the dialog needs to know about the activity it changes. */
export interface TypeTarget {
  id: string;
  type_key: string;
  type_label: string;
  type_from: string;
  type_watch_name?: string | null;
  type_same_watch_ok?: boolean;
}

/** Lower case, no accents: "Løb", "lob" and "LØB" meet ("ø" and "æ" have no accent to strip, so they are mapped). */
export function fold(s: string): string {
  return s
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/ø/gi, 'o')
    .replace(/æ/gi, 'ae')
    .replace(/å/gi, 'a')
    .toLowerCase()
    .trim();
}

const squash = (s: string) => fold(s).replace(/[^a-z0-9]/g, '');

/** Types matching the text (label first, then aliases), best first. Names are compared without spaces too. */
export function searchTypes(types: readonly ActivityTypeInfo[], text: string): ActivityTypeInfo[] {
  const q = fold(text);
  const c = squash(text);
  if (!q) return [];
  const scored: [number, number, ActivityTypeInfo][] = [];
  types.forEach((t, i) => {
    const label = fold(t.label);
    const names = t.aliases.map(fold);
    let score = 0;
    if (label === q || squash(t.label) === c) score = 6;
    else if (label.startsWith(q) || squash(t.label).startsWith(c)) score = 5;
    else if (names.some((n) => n === q || squash(n) === c)) score = 4;
    else if (label.split(/[\s/-]+/).some((w) => w.startsWith(q))) score = 3;
    else if (label.includes(q) || squash(t.label).includes(c)) score = 2;
    else if (names.some((n) => n.includes(q) || squash(n).includes(c))) score = 1;
    if (score > 0) scored.push([score, i, t]);
  });
  return scored.sort((a, b) => b[0] - a[0] || a[1] - b[1]).map((s) => s[2]);
}

function TypeOption({ t, checked, onPick, hint }: { t: ActivityTypeInfo; checked: boolean; onPick: () => void; hint?: string }) {
  return (
    <label className="typed__opt">
      <input type="radio" name="activity-type" value={t.key} checked={checked} onChange={onPick} />
      <span className="typed__label">{t.label}</span>
      {hint ? <span className="typed__hint">{hint}</span> : null}
    </label>
  );
}

function Picker({ data, selected, onPick }: { data: ActivityTypesResponse; selected: string; onPick: (key: string) => void }) {
  const [search, setSearch] = useState('');
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const byKey = useMemo(() => new Map(data.types.map((t) => [t.key, t])), [data.types]);
  const groupLabel = useMemo(() => new Map(data.groups.map((g) => [g.key, g.label])), [data.groups]);
  const used = data.used.map((k) => byKey.get(k)).filter((t): t is ActivityTypeInfo => !!t);
  const found = search.trim() ? searchTypes(data.types, search) : null;

  const toggle = (key: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  return (
    <div className="typed">
      <TextField
        label="Search types"
        type="search"
        autoComplete="off"
        placeholder="Padel, løb, yoga"
        value={search}
        onChange={(e) => setSearch(e.target.value)}
      />
      <div role="radiogroup" aria-label="Activity type" className="typed__lists">
        {found ? (
          found.length === 0 ? (
            <p className="list-hint" role="status">
              No type matches “{search.trim()}”.
            </p>
          ) : (
            <div className="typed__flat" role="status" aria-label={`${found.length} matching types`}>
              {found.map((t) => (
                <TypeOption key={t.key} t={t} checked={t.key === selected} onPick={() => onPick(t.key)} hint={groupLabel.get(t.group)} />
              ))}
            </div>
          )
        ) : (
          <>
            {used.length > 0 ? (
              <section className="typed__group" aria-label="Used before">
                <h3 className="section-label">Used before</h3>
                <div className="typed__flat">
                  {used.map((t) => (
                    <TypeOption key={t.key} t={t} checked={t.key === selected} onPick={() => onPick(t.key)} />
                  ))}
                </div>
              </section>
            ) : null}
            {data.groups.map((g) => {
              const members = data.types.filter((t) => t.group === g.key);
              if (members.length === 0) return null;
              const isOpen = open.has(g.key);
              return (
                <section key={g.key} className="typed__group">
                  <h3 className="typed__head">
                    <button type="button" aria-expanded={isOpen} onClick={() => toggle(g.key)}>
                      <span>{g.label}</span>
                      <span className="typed__count">{members.length}</span>
                    </button>
                  </h3>
                  {isOpen ? (
                    <div className="typed__flat">
                      {members.map((t) => (
                        <TypeOption key={t.key} t={t} checked={t.key === selected} onPick={() => onPick(t.key)} />
                      ))}
                    </div>
                  ) : null}
                </section>
              );
            })}
          </>
        )}
      </div>
    </div>
  );
}

/**
 * "Change type": pick a type for this activity, or (when the activity carries a watch name that can
 * stand for a family) for everything recorded under that name. "Use the watch's type" undoes it.
 */
export function TypeDialog({ activity, onClose }: { activity: TypeTarget; onClose: () => void }) {
  const types = useActivityTypes();
  const set = useSetType(activity.id);
  const [selected, setSelected] = useState(activity.type_key);
  const canRule = activity.type_same_watch_ok === true && !!activity.type_watch_name;
  // On by default only when Nimrag does not know the watch's activity (or a rule is already set). For a
  // known one ("Run") a rule would change every run, so that has to be ticked on purpose.
  const [same, setSame] = useState(activity.type_from === 'rule' || (activity.type_from === 'name' && activity.type_key === 'other'));
  const chosen = activity.type_from === 'you' || activity.type_from === 'rule';
  const done = () => onClose();
  const pending = set.isPending;

  return (
    <Modal
      title="Change type"
      description={`Now: ${activity.type_label}${activity.type_from === 'you' ? ' (your choice)' : activity.type_from === 'rule' ? ' (your rule)' : ''}.`}
      onClose={() => {
        if (!pending) onClose();
      }}
      footer={
        <>
          <Button size="lg" onClick={onClose} disabled={pending}>
            Cancel
          </Button>
          <Button
            size="lg"
            variant="primary"
            aria-busy={pending}
            disabled={pending || selected === activity.type_key}
            onClick={() => set.mutate({ type: selected, same_watch_activity: canRule && same }, { onSuccess: done })}
          >
            Save
          </Button>
        </>
      }
    >
      {types.isPending ? <p className="list-hint">Loading types</p> : null}
      {types.isError ? (
        <p className="status-msg status-msg--error" role="alert">
          Could not load the types. {errorText(types.error)}
        </p>
      ) : null}
      {chosen ? (
        <div className="typed__undo">
          <Button disabled={pending} onClick={() => set.mutate({ type: null, same_watch_activity: activity.type_from === 'rule' }, { onSuccess: done })}>
            Use the watch&rsquo;s type
          </Button>
        </div>
      ) : null}
      {canRule ? (
        <label className="typed__rule">
          <input type="checkbox" checked={same} onChange={(e) => setSame(e.target.checked)} />
          <span>Use this for all activities recorded as &ldquo;{activity.type_watch_name}&rdquo; on the watch</span>
        </label>
      ) : null}
      {types.data ? <Picker data={types.data} selected={selected} onPick={setSelected} /> : null}
      {set.isError ? (
        <p className="status-msg status-msg--error" role="alert">
          Could not change the type. {errorText(set.error)}
        </p>
      ) : null}
    </Modal>
  );
}

/**
 * The "Change type" button of an activity page, with the hint under it when Nimrag does not know
 * the watch's sport yet; it owns the dialog.
 */
export function TypeControl({ a }: { a: TypeTarget }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="type-hint">
      {a.type_from === 'unknown' ? <span>Nimrag does not know this sport yet.</span> : null}
      <Button size="md" onClick={() => setOpen(true)}>
        <PencilIcon size={16} /> {a.type_from === 'unknown' ? 'Choose type' : 'Change type'}
      </Button>
      {open ? <TypeDialog activity={a} onClose={() => setOpen(false)} /> : null}
    </div>
  );
}
