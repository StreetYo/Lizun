import { agents, type AgentNotice } from './agents.svelte';
import { fileTray } from './fileTray.svelte';
import { media } from './media.svelte';
import { preferences } from './preferences.svelte';
import { activities, type LiveActivity } from './widgets/activities.svelte';
import { widgetLayout } from './widgets/layout.svelte';
import { widgetRegistry } from './widgets/registry.svelte';

/** Something going on that the closed island can show. */
export type MiniActivity =
  | { kind: 'media' }
  | { kind: 'tray'; count: number }
  | { kind: 'widget'; widgetId: string; activity: LiveActivity };

/** What the closed island shows: the eyes, which look around and blink, alone or with what an AI
 * agent has just said, or something going on. */
export type MiniContent = MiniActivity | { kind: 'eyes' } | { kind: 'notice'; notice: AgentNotice };

const EYES: MiniContent = { kind: 'eyes' };

class MiniIsland {
  /** What is going on, one thing at a time: the current track, then files in the tray, then
   * widget activities in the order the widgets have in the island (so the user sets their
   * priority by moving widgets). Hidden widgets show nothing. */
  activity = $derived.by((): MiniActivity | null => {
    if (media.nowPlaying) return { kind: 'media' };
    if (fileTray.files.length) return { kind: 'tray', count: fileTray.files.length };
    for (const entry of widgetLayout(widgetRegistry.widgets)) {
      const activity = activities.byWidget[entry.id];
      if (entry.enabled && activity) return { kind: 'widget', widgetId: entry.id, activity };
    }
    return null;
  });

  /** What an agent has just said, or else the eyes alone, unless the settings let the activity
   * show. Null when there is nothing to show, and the mini island then goes into the edge. */
  content = $derived.by((): MiniContent | null => {
    if (agents.announced) return { kind: 'notice', notice: agents.announced };
    if (preferences.value.eyesOnly) return EYES;
    return this.activity ?? (preferences.value.idleEyes ? EYES : null);
  });
}

export const miniIsland = new MiniIsland();
