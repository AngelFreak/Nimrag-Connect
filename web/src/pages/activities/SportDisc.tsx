import type { ReactNode } from 'react';
import {
  ActivitiesIcon,
  AirIcon,
  BoltIcon,
  ClimbingIcon,
  CombatIcon,
  CycleIcon,
  DivingIcon,
  GamesIcon,
  GymIcon,
  HeartIcon,
  HikeIcon,
  MindIcon,
  MotorIcon,
  OutdoorIcon,
  RacketIcon,
  RunIcon,
  StrengthIcon,
  SwimIcon,
  TeamIcon,
  WalkIcon,
  WaterIcon,
  WheelchairIcon,
  WinterIcon,
} from '../../components';

type Glyph = (size: number) => ReactNode;

/** The glyph of each sport kind the API knows, then of each type group that has none of its own; anything else gets the "other" heart. */
const GLYPHS: Record<string, Glyph> = {
  all: (size) => <ActivitiesIcon size={size} />,
  run: (size) => <RunIcon size={size} />,
  cycle: (size) => <CycleIcon size={size} />,
  walk: (size) => <WalkIcon size={size} />,
  hike: (size) => <HikeIcon size={size} />,
  swim: (size) => <SwimIcon size={size} />,
  strength: (size) => <StrengthIcon size={size} />,
  training: (size) => <BoltIcon size={size} />,
  other: (size) => <HeartIcon size={size} />,
  gym: (size) => <GymIcon size={size} />,
  racket: (size) => <RacketIcon size={size} />,
  team: (size) => <TeamIcon size={size} />,
  water: (size) => <WaterIcon size={size} />,
  diving: (size) => <DivingIcon size={size} />,
  winter: (size) => <WinterIcon size={size} />,
  combat: (size) => <CombatIcon size={size} />,
  climbing: (size) => <ClimbingIcon size={size} />,
  outdoor: (size) => <OutdoorIcon size={size} />,
  motor: (size) => <MotorIcon size={size} />,
  air: (size) => <AirIcon size={size} />,
  wheelchair: (size) => <WheelchairIcon size={size} />,
  mind: (size) => <MindIcon size={size} />,
  games: (size) => <GamesIcon size={size} />,
};

/** A group whose types are runs, rides or walks draws the sport glyph of that kind. */
const GROUP_KIND: Record<string, string> = { running: 'run', cycling: 'cycle', walking: 'walk', swimming: 'swim' };

/**
 * The glyph (and colour) key of an activity: its kind when the kind has a glyph of its own, else the
 * glyph of its type group, else the heart. Every group of the catalogue has one (a test checks it).
 */
export function glyphKey(kind: string, group?: string | null): string {
  if (kind !== 'other' && GLYPHS[kind]) return kind;
  if (group) {
    const g = GROUP_KIND[group] ?? group;
    if (g !== 'other' && GLYPHS[g]) return g;
  }
  return GLYPHS[kind] ? kind : 'other';
}

/** The glyph of a sport kind (and type group) at a size, as an element. */
export function sportIcon(kind: string, size: number, group?: string | null): ReactNode {
  return (GLYPHS[glyphKey(kind, group)] ?? GLYPHS['other']!)(size);
}

/**
 * Round sport icon. `tone="solid"` is the white glyph on the sport's colour (list rows); `"soft"` is the
 * grey disc of the activity page title. Decorative: the name next to it says the sport.
 */
export function SportDisc({ kind, group, size = 40, tone = 'solid' }: { kind: string; group?: string | null; size?: number; tone?: 'solid' | 'soft' }) {
  const key = glyphKey(kind, group);
  return (
    <span className={`sport-disc sport-disc--${tone}`} data-kind={key} style={{ width: size, height: size }} aria-hidden="true">
      {sportIcon(kind, Math.round(size * 0.55), group)}
    </span>
  );
}
