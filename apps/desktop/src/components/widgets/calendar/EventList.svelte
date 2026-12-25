<script lang="ts">
  import type { CalendarEvent } from '../../../lib/calendar.svelte';
  import { countdown, hasEnded, keyed, timeLabel, type CalendarContext, type Day } from '../../../lib/calendarEvents';
  import { t } from '../../../lib/i18n.svelte';

  /** `max` rows are shown; with more events the last one says how many are left. */
  let { context, day, events, max = Infinity }: { context: CalendarContext; day: Day; events: CalendarEvent[]; max?: number } =
    $props();

  const shown = $derived(events.length > max ? events.slice(0, max - 1) : events);
  const rows = $derived(keyed(shown));
  const { now, zone, hints } = $derived(context);

  /** Key of the event whose time the pointer is on; its countdown is shown, second by second. */
  let hovered = $state<string | null>(null);
  let exactly = $state(0);

  $effect(() => {
    if (!hovered || !hints) return;
    exactly = Date.now();
    const timer = setInterval(() => (exactly = Date.now()), 1000);
    return () => clearInterval(timer);
  });
</script>

<ul>
  {#each rows as { event, key } (key)}
    <li
      class="event"
      class:all-day={event.allDay}
      class:now={!event.allDay && event.start <= now && event.end > now}
      class:ended={hasEnded(event, now)}
    >
      <span
        class="time"
        class:hints
        role="presentation"
        onpointerenter={() => (hovered = key)}
        onpointerleave={() => hovered === key && (hovered = null)}
      >{timeLabel(event, day, zone)}</span>
      <span class="title" title={hints ? [event.title, event.location].filter(Boolean).join(' · ') : undefined}>
        {event.title || t('calendar.untitled')}
      </span>
      {#if hints && hovered === key}
        <span class="countdown" role="tooltip">{countdown(event, Math.max(now, exactly), zone)}</span>
      {/if}
    </li>
  {/each}
  {#if shown.length < events.length}
    <li class="more">{t('calendar.more', { count: events.length - shown.length })}</li>
  {/if}
</ul>

<style>
  /* The column of times is wider only where "All day" is long. */
  ul {
    display: grid;
    grid-template-columns: minmax(58px, max-content) 3px minmax(0, 1fr);
    gap: 2px 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .event {
    position: relative;
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    align-items: center;
    height: 22px;
    font-size: 13px;
  }

  .event::before {
    content: '';
    grid-column: 2;
    grid-row: 1;
    height: 14px;
    border-radius: 2px;
    background: var(--accent);
  }

  .event.all-day::before {
    background: var(--text-tertiary);
  }

  .event.ended::before {
    background: var(--text-tertiary);
    opacity: 0.6;
  }

  .ended .time,
  .ended .title {
    color: var(--text-tertiary);
  }

  .time {
    grid-column: 1;
    grid-row: 1;
    font-size: 11.5px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .now .time {
    color: var(--accent);
  }

  .time.hints:hover {
    color: var(--text);
  }

  .countdown {
    position: absolute;
    bottom: calc(100% + 2px);
    left: -6px;
    z-index: 2;
    padding: 3px 8px;
    border-radius: 8px;
    background: var(--card-raised);
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.5);
    font-size: 11.5px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
    animation: appear 120ms ease-out;
  }

  @keyframes appear {
    from {
      opacity: 0;
      translate: 0 2px;
    }
  }

  .title {
    grid-column: 3;
    grid-row: 1;
    min-width: 0;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .more {
    grid-column: 3;
    font-size: 12px;
    color: var(--text-tertiary);
  }
</style>
