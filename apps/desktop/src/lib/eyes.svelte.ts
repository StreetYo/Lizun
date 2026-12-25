import { untrack } from 'svelte';
import { prefersReducedMotion } from 'svelte/motion';
import { agents, type AgentNotice } from './agents.svelte';
import { calendar } from './calendar.svelte';
import { clipboardHistory } from './clipboard.svelte';
import { fileTray } from './fileTray.svelte';
import { COLLAPSED_HEIGHT } from './geometry';
import { media } from './media.svelte';
import { invoke, listen } from './platform';
import { preferences } from './preferences.svelte';
import { activities, type ActivityIcon } from './widgets/activities.svelte';
import { widgetLayout } from './widgets/layout.svelte';
import { widgetRegistry } from './widgets/registry.svelte';

const SECOND = 1000;
const MINUTE = 60 * SECOND;

/** What the core tells about the computer and its user (see src-tauri/src/eyes.rs). */
interface Senses {
  away: boolean;
  dragging: boolean;
  /** Where the mouse is in the page, while the eyes follow it or something is dragged. */
  mouse: [number, number] | null;
  busy: boolean;
  lowBattery: boolean;
}

const NOTHING: Senses = { away: false, dragging: false, mouse: null, busy: false, lowBattery: false };

/** Something the eyes do for a moment before they are calm again. */
interface Act {
  ms: number;
  /** An act gives way to another of the same or a higher rank. */
  rank: number;
  /** Worth bringing the mini island out of the edge for. */
  comesOut?: boolean;
  /** When the island is open, it waits a little for the island to close. */
  waits?: boolean;
}

const ACTS = {
  /** The eyes follow the mouse. */
  watching: { ms: 6 * SECOND, rank: 0 },
  /** The mouse has been hanging around the island. */
  suspicious: { ms: 3 * SECOND, rank: 0 },
  groove: { ms: 12 * SECOND, rank: 1 },
  focus: { ms: 6 * SECOND, rank: 1, comesOut: true },
  dizzy: { ms: 5 * SECOND, rank: 1, comesOut: true },
  wink: { ms: 1.3 * SECOND, rank: 2, comesOut: true },
  sad: { ms: 4 * SECOND, rank: 2, comesOut: true },
  surprise: { ms: 3 * SECOND, rank: 3, comesOut: true, waits: true },
  joy: { ms: 2.6 * SECOND, rank: 3, comesOut: true, waits: true },
  love: { ms: 3.2 * SECOND, rank: 3, comesOut: true, waits: true },
} satisfies Record<string, Act>;

export type Reaction = keyof typeof ACTS;
export type Mood = Reaction | 'calm' | 'asleep' | 'eager';

/** Where the eyes are: out in the mini island, waiting in the top edge, behind the open island,
 * or nowhere, when the mini island shows something else or nothing at all. */
export type EyesPlace = 'out' | 'edge' | 'open' | 'nowhere';

/** How often calm eyes find something to do: now and then, not all the time. */
const RESTLESS_MS = [20 * SECOND, 50 * SECOND] as const;
/** The eyes lose interest in a mouse that stopped. */
const STILL_MS = 1.5 * SECOND;
const HANGING_AROUND = { distance: 220, ms: 2.5 * SECOND };
/** Something dragged this close to the island may be meant for it. */
const EAGER_DISTANCE = 600;
const WAIT_FOR_CLOSING_MS = 10 * SECOND;
/** The same thing over and over, such as copying, brings the mini island out once in a while. */
const OUT_AGAIN_MS = 10 * SECOND;
const EVENT_SOON_MS = 5 * MINUTE;
/** The core notices that the user has gone after this long (`AWAY_AFTER`). */
const AWAY_AFTER_MS = 3 * MINUTE;
const MISSED_YOU_MS = 60 * MINUTE;
const POKES = { count: 3, ms: SECOND };
/** How far the eyes can look to the sides, up and down, in pixels. */
const GAZE = { x: 14, up: 4, down: 6 };

/** How the eyes take what an AI agent says. */
const AGENT_MOODS: Record<AgentNotice['event'], Reaction> = { done: 'joy', waiting: 'surprise', failed: 'sad', news: 'joy' };

/** A widget with one of these at the start of its activity is timing something... */
const TIMING = new Set<ActivityIcon | undefined>(['timer', 'hourglass', 'target']);
/** ...and with one of these it has something to be glad about. */
const DONE = new Set<ActivityIcon | undefined>(['check-circle', 'trophy']);

const between = ([from, to]: readonly [number, number]) => from + Math.random() * (to - from);

/** The moods of the eyes in the mini island: what they notice and how they feel about it. One
 * mood at a time; everything but sleep lasts a moment, and in between the eyes are calm. */
class Eyes {
  senses = $state.raw<Senses>(NOTHING);
  act = $state.raw<Reaction | null>(null);
  #place = $state<EyesPlace>('nowhere');

  readonly enabled = $derived.by(() => {
    const { eyeMoods, eyesOnly, idleEyes, islandVisibility } = preferences.value;
    const shown = (eyesOnly || idleEyes || agents.announced !== null) && islandVisibility !== 'hidden';
    return preferences.loaded && eyeMoods && shown && !prefersReducedMotion.current;
  });

  /** Something is being dragged near the island. */
  readonly eager = $derived(this.enabled && this.senses.dragging && this.#distance(this.senses.mouse) < EAGER_DISTANCE);

  readonly mood = $derived.by((): Mood => {
    if (!this.enabled) return 'calm';
    if (this.eager) return 'eager';
    if (this.act) return this.act;
    return this.senses.away && !this.#playing ? 'asleep' : 'calm';
  });

  /** Where the eyes look, from the middle; null when nothing in particular holds them. */
  readonly gaze = $derived.by((): { x: number; y: number } | null => {
    const { mouse } = this.senses;
    if (!mouse || !['eager', 'watching', 'suspicious'].includes(this.mood)) return null;
    const [dx, dy] = this.#from(mouse);
    const distance = Math.hypot(dx, dy) || 1;
    const share = Math.min(1, distance / 300) / distance;
    return { x: dx * share * GAZE.x, y: dy * share * (dy < 0 ? GAZE.up : GAZE.down) };
  });

  readonly #playing = $derived(media.nowPlaying?.playing === true);
  readonly #timing = $derived(
    widgetLayout(widgetRegistry.widgets).some(
      ({ id, enabled }) => enabled && TIMING.has(activities.byWidget[id]?.leading?.icon),
    ),
  );

  #comeOut: (ms: number) => void = () => {};
  #ending: ReturnType<typeof setTimeout> | undefined;
  #losingInterest: ReturnType<typeof setTimeout> | undefined;
  #waiting: { act: Reaction; until: number } | null = null;
  /** When each act last brought the mini island out. */
  #cameOut = new Map<Reaction, number>();
  #goneSince = 0;
  #nearSince = 0;
  #pokes: number[] = [];

  /** Connects the eyes to the island; called while the island component starts. `place` tells
   * where the eyes are, `comeOut` brings the mini island out of the edge for a while. */
  attach(place: () => EyesPlace, comeOut: (ms: number) => void): void {
    this.#comeOut = comeOut;
    $effect(() => {
      const stop = listen<Senses>('eyes://sensed', (senses) => this.sensed(senses));
      return () => void stop.then((unlisten) => unlisten());
    });
    $effect(() => {
      this.#place = place();
    });

    const watch = $derived(!this.enabled ? 'off' : this.act === 'watching' || this.act === 'suspicious' ? 'mouse' : 'moods');
    $effect(() => {
      if (watch === 'off') untrack(() => this.#reset());
      invoke('eyes_watch', { watch }).catch((err) => console.warn('eyes', err));
    });

    // What happened while the island was open and is still worth a reaction.
    $effect(() => {
      if (this.#place !== 'out' || !this.#waiting) return;
      const { act, until } = this.#waiting;
      this.#waiting = null;
      // Once the closing animation is over. The mini island may have gone into the edge by then.
      setTimeout(() => Date.now() < until && this.react(act), 350);
    });

    // Calm eyes find something to do now and then.
    $effect(() => {
      if (!this.enabled || this.#place !== 'out' || this.mood !== 'calm') return;
      const timer = setTimeout(() => this.#start(this.#pastime()), between(RESTLESS_MS));
      return () => clearTimeout(timer);
    });

    const track = $derived(this.#playing ? `${media.nowPlaying?.title}|${media.nowPlaying?.artist}` : null);
    $effect(() => {
      if (track !== null) untrack(() => this.react('groove'));
    });
    $effect(() => {
      if (this.#timing) untrack(() => this.react('focus'));
    });

    let lastCopy = Date.now();
    $effect(() => {
      const copiedAt = clipboardHistory.entries[0]?.copiedAt ?? 0;
      if (copiedAt <= lastCopy) return;
      lastCopy = copiedAt;
      untrack(() => this.react('wink'));
    });

    const icons = new Map<string, ActivityIcon | undefined>();
    $effect(() => {
      let glad = false;
      for (const [id, { leading }] of Object.entries(activities.byWidget)) {
        const icon = leading?.icon;
        const before = icons.get(id);
        // The first activity after the start is not news. After a timer comes the break.
        if (icons.has(id) && icon !== before) glad ||= DONE.has(icon) || (TIMING.has(before) && icon === 'coffee');
        icons.set(id, icon);
      }
      for (const id of icons.keys()) if (!(id in activities.byWidget)) icons.delete(id);
      if (glad) untrack(() => this.react('joy'));
    });

    // An agent the user is looking at gets a smile too, if the eyes are out anyway.
    $effect(() => {
      const { news } = agents;
      if (!news) return;
      untrack(() => {
        if (!news.seen || this.#place === 'out') this.react(AGENT_MOODS[news.notice.event]);
      });
    });

    const announced = new Set<string>();
    $effect(() => {
      if (!this.enabled) return;
      const look = () => {
        const now = Date.now();
        for (const { start, title, allDay } of calendar.snapshot.events) {
          const key = `${start}|${title}`;
          if (allDay || start <= now || start - now > EVENT_SOON_MS || announced.has(key)) continue;
          announced.add(key);
          this.react('surprise');
        }
      };
      untrack(look);
      const timer = setInterval(look, 20 * SECOND);
      return () => clearInterval(timer);
    });
  }

  /** Something happened; the eyes show it if they are there to be seen. */
  react(act: Reaction): void {
    if (!this.enabled || this.#place === 'nowhere') return;
    const { ms, rank, comesOut, waits }: Act = ACTS[act];
    const now = Date.now();
    if (this.#place === 'open') {
      if (waits) this.#waiting = { act, until: now + WAIT_FOR_CLOSING_MS };
      return;
    }
    // In the edge this is seen only if something brings the mini island out: this act itself,
    // or, for a new track, the island's own setting.
    this.#start(act);
    // Eyes that are out already stay until the act is over, unless it is a mere pastime.
    const out = this.#place === 'out' ? rank > 1 : comesOut && preferences.value.showOnEyeMoods;
    if (!out || now - (this.#cameOut.get(act) ?? 0) < OUT_AGAIN_MS) return;
    this.#cameOut.set(act, now);
    this.#comeOut(ms);
  }

  /** The mini island was clicked; a few quick clicks please the eyes. */
  poke(): void {
    const now = Date.now();
    this.#pokes = [...this.#pokes.filter((at) => now - at < POKES.ms), now];
    if (this.#pokes.length < POKES.count) return;
    this.#pokes = [];
    this.react('love');
  }

  sensed(senses: Senses): void {
    const before = this.senses;
    // Files on their way out of the tray are not meant for the island.
    if (fileTray.draggingOut) senses = { ...senses, dragging: false };
    this.senses = senses;
    const now = Date.now();
    if (senses.away && !before.away) this.#goneSince = now - AWAY_AFTER_MS;
    if (!senses.away && before.away && now - this.#goneSince >= MISSED_YOU_MS) this.react('love');
    if (senses.busy && !before.busy) this.react('dizzy');
    if (senses.lowBattery && !before.lowBattery) this.react('sad');
    if (this.act === 'watching') this.#follow(before.mouse, senses.mouse, now);
  }

  #follow(before: Senses['mouse'], mouse: Senses['mouse'], now: number): void {
    if (!mouse || (before && before[0] === mouse[0] && before[1] === mouse[1])) return;
    this.#keepInterest();
    if (this.#distance(mouse) > HANGING_AROUND.distance) this.#nearSince = 0;
    else if (!this.#nearSince) this.#nearSince = now;
    else if (now - this.#nearSince >= HANGING_AROUND.ms) this.#start('suspicious');
  }

  #keepInterest(): void {
    clearTimeout(this.#losingInterest);
    this.#losingInterest = setTimeout(() => this.act === 'watching' && this.#stop(), STILL_MS);
  }

  /** What calm eyes do next: whatever goes on, or a look at what the mouse is up to. */
  #pastime(): Reaction {
    const ideas: Reaction[] = ['watching'];
    if (this.#playing) ideas.push('groove', 'groove');
    if (this.#timing) ideas.push('focus');
    if (this.senses.busy) ideas.push('dizzy');
    if (this.senses.lowBattery) ideas.push('sad');
    return ideas[Math.floor(Math.random() * ideas.length)];
  }

  #start(act: Reaction): void {
    if (this.act && ACTS[this.act].rank > ACTS[act].rank) return;
    clearTimeout(this.#ending);
    clearTimeout(this.#losingInterest);
    this.#nearSince = 0;
    this.act = act;
    this.#ending = setTimeout(() => (this.act = null), ACTS[act].ms);
    if (act === 'watching') this.#keepInterest();
  }

  #stop(): void {
    clearTimeout(this.#ending);
    clearTimeout(this.#losingInterest);
    this.act = null;
  }

  /** The eyes stop noticing things. */
  #reset(): void {
    this.#stop();
    this.senses = NOTHING;
    this.#waiting = null;
  }

  /** From the eyes, in the middle of the mini island, to a place in the page. */
  #from([x, y]: [number, number]): [number, number] {
    return [x - window.innerWidth / 2, y - COLLAPSED_HEIGHT / 2];
  }

  #distance(mouse: Senses['mouse']): number {
    return mouse ? Math.hypot(...this.#from(mouse)) : Infinity;
  }
}

export const eyes = new Eyes();
