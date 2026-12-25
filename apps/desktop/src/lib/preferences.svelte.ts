import { invoke, listen } from './platform';

/** How the island looks while collapsed (see src-tauri/src/preferences.rs). */
export type IslandVisibility = 'always' | 'autoHide' | 'hidden';

/** Shape of the mini island (see src-tauri/src/preferences.rs). */
export type MiniIslandShape = 'notch' | 'pill';

/** A widget's place in the island (see src-tauri/src/preferences.rs). */
export interface WidgetSlot {
  id: string;
  enabled: boolean;
  /** Row of the island, counted from 0 (below `WIDGET_ROWS`). */
  row: number;
}

/** The island shows its widgets in up to this many rows (see src-tauri/src/preferences.rs). */
export const WIDGET_ROWS = 2;

/** What a global shortcut does (see `Action` in src-tauri/src/hotkeys.rs). */
export type HotkeyAction = 'toggleIsland' | 'playPause' | 'nextTrack' | 'previousTrack';

/** Shortcut of each action, written like `Ctrl+Alt+Space` (see lib/hotkeys.svelte.ts); null turns it off. */
export type Hotkeys = Record<HotkeyAction, string | null>;

export interface Preferences {
  /** Interface language: a code such as `ru`, or `system` to follow Windows (see i18n.svelte.ts). */
  language: string;
  islandVisibility: IslandVisibility;
  /** Joined to the top edge like a notch, or a capsule floating just below it. */
  miniIslandShape: MiniIslandShape;
  /** With the pill-shaped mini island, the open island floats below the top edge too. */
  floatingPanel: boolean;
  /** The mini island shows nothing but the eyes, whatever goes on. */
  eyesOnly: boolean;
  /** With nothing to show, the mini island stays out with eyes that look around and blink. */
  idleEyes: boolean;
  /** The eyes react to what goes on (see lib/eyes.svelte.ts). */
  eyeMoods: boolean;
  /** How long the mini island stays in "hide after a delay" mode (200–10000 ms). */
  autoHideDelayMs: number;
  /** In "hide after a delay" mode, show the mini island when a track starts, pauses or changes. */
  showOnMediaChange: boolean;
  /** In "hide after a delay" mode, show the mini island when the eyes react to something. */
  showOnEyeMoods: boolean;
  /** How long the cursor has to stay on the island before it opens (0–2000 ms). */
  openDelayMs: number;
  /** The mini island goes into the edge while the mouse is near, so that what is behind it can be
   * clicked. Only the top edge itself opens the island then. */
  makeWay: boolean;
  /** How close the mouse has to come for that: the radius of a half circle around the middle of the
   * mini island (0–400 px). On the mini island itself is always close enough. */
  makeWayDistance: number;
  /** Accept media from the Lizun browser extension. */
  browserMedia: boolean;
  /** Port the extension connects to (1024–65535). */
  browserMediaPort: number;
  /** Let AI agents such as Claude Code and Codex connect (see src-tauri/src/agents). */
  agents: boolean;
  /** Port the agents connect to (1024–65535). */
  agentPort: number;
  /** Show in the island when an agent is done, needs the user or was stopped by an error. */
  agentNotices: boolean;
  /** Order of the widgets in the island and which of them are shown (see lib/widgets/layout.svelte.ts). */
  widgets: WidgetSlot[];
  /** Keep a history of copied text and pictures for the island's Clipboard tab. */
  clipboardHistory: boolean;
  /** Which kinds of clips the history keeps. A copy counts as its first kind: files, text, picture. */
  clipboardText: boolean;
  clipboardPictures: boolean;
  clipboardFiles: boolean;
  /** How long history entries stay, in hours (0–8760); 0 keeps them until the limit pushes them out. */
  clipboardLifetimeHours: number;
  /** Whether the history keeps at most `clipboardLimit` entries. */
  clipboardLimitEnabled: boolean;
  /** Most entries the history keeps when it is limited (1–1000). */
  clipboardLimit: number;
  /** Global shortcuts for the island and the music. */
  hotkeys: Hotkeys;
  /** Download new versions in the background and install them while the computer is idle. */
  autoUpdate: boolean;
}

const DEFAULTS: Preferences = {
  language: 'system',
  islandVisibility: 'always',
  miniIslandShape: 'notch',
  floatingPanel: false,
  eyesOnly: true,
  idleEyes: true,
  eyeMoods: true,
  autoHideDelayMs: 1000,
  showOnMediaChange: true,
  showOnEyeMoods: true,
  openDelayMs: 100,
  makeWay: true,
  makeWayDistance: 80,
  browserMedia: true,
  browserMediaPort: 6869,
  agents: false,
  agentPort: 6870,
  agentNotices: true,
  widgets: [],
  clipboardHistory: true,
  clipboardText: true,
  clipboardPictures: true,
  clipboardFiles: true,
  clipboardLifetimeHours: 24,
  clipboardLimitEnabled: true,
  clipboardLimit: 50,
  hotkeys: { toggleIsland: 'Alt+Shift+Space', playPause: null, nextTrack: null, previousTrack: null },
  autoUpdate: true,
};

/** Preferences shared by all windows; changes made anywhere arrive through an event. */
class PreferencesStore {
  value = $state<Preferences>({ ...DEFAULTS });
  /** False until the saved preferences have been read. */
  loaded = $state(false);

  #started: Promise<void> | null = null;

  /** Reads the saved preferences once; later calls wait for the same read. */
  start(): Promise<void> {
    this.#started ??= (async () => {
      await listen<Preferences>('preferences://changed', (next) => (this.value = next));
      this.value = { ...DEFAULTS, ...(await invoke<Preferences>('preferences_get')) };
      this.loaded = true;
    })();
    return this.#started;
  }

  /** The change shows at once (a dropped widget must not jump back while it is saved) and is
   * undone if saving fails. */
  async update(patch: Partial<Preferences>): Promise<void> {
    const previous = this.value;
    this.value = { ...previous, ...patch };
    try {
      this.value = await invoke<Preferences>('preferences_set', { preferences: this.value });
    } catch (err) {
      this.value = previous;
      throw err;
    }
  }
}

export const preferences = new PreferencesStore();
