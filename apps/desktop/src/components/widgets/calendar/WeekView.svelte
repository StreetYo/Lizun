<script lang="ts">
  import type { Snippet } from 'svelte';
  import { dayAt, emptyText, listOf, overlaps, type CalendarContext } from '../../../lib/calendarEvents';
  import { i18n } from '../../../lib/i18n.svelte';
  import Empty from './Empty.svelte';
  import EventList from './EventList.svelte';

  /** `notice` takes the place of the events while there is no calendar to read them from. */
  let { context, notice, warning }: { context: CalendarContext; notice?: Snippet; warning: Snippet } = $props();

  /** Rows that fit under the week. */
  const MAX_ROWS = 4;
  const DAYS_BEFORE = 2;

  /** The listed day, in days from today. */
  let offset = $state(0);

  const { now, zone, events } = $derived(context);
  const days = $derived(
    Array.from({ length: 7 }, (_, i) => {
      const day = dayAt(zone, now, i - DAYS_BEFORE);
      return {
        ...day,
        offset: i - DAYS_BEFORE,
        number: String(zone.fields(day.start).day).padStart(2, '0'),
        weekday: zone.format(day.start, { weekday: 'short' }, i18n.language).toLocaleUpperCase(i18n.language),
        // Not the first letter of the name: in Chinese all of them start the same.
        initial: zone.format(day.start, { weekday: 'narrow' }, i18n.language),
        hasEvents: events.some((event) => overlaps(event, day)),
      };
    }),
  );
  const selected = $derived(days[offset + DAYS_BEFORE]);
  const month = $derived(zone.format(selected.start, { month: 'short' }, i18n.language));
  const listed = $derived(listOf(selected, context));
</script>

<section>
  <div class="head">
    <span class="month">{month}<span class="warning">{@render warning()}</span></span>
    <div class="week">
      {#each days as day (day.start)}
        <button
          class="day"
          class:today={day.offset === 0}
          class:past={day.offset < 0}
          class:selected={day.offset === offset}
          onclick={() => (offset = day.offset)}
        >
          <span class="weekday">{day.offset === 0 ? day.weekday : day.initial}</span>
          <span class="number">{day.number}</span>
          <span class="dot" class:on={day.hasEvents}></span>
        </button>
      {/each}
    </div>
  </div>
  {#if notice}
    {@render notice()}
  {:else if listed.length}
    <div class="events"><EventList {context} day={selected} events={listed} max={MAX_ROWS} /></div>
  {:else}
    <Empty text={emptyText(selected, context)} />
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    width: 300px;
    padding-top: 4px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .month {
    position: relative;
    min-width: 52px;
    font-size: 28px;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.1;
  }

  .warning {
    position: absolute;
    top: -2px;
    right: -10px;
    letter-spacing: 0;
    line-height: 1;
  }

  /* The days share what the month's name leaves, which is little for names such as "сент.". */
  .week {
    flex: 1;
    min-width: 0;
    display: flex;
    justify-content: space-between;
    mask-image: linear-gradient(90deg, transparent, #000 12%, #000 88%, transparent);
  }

  .day {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 28px;
    padding-bottom: 3px;
    border-radius: 8px;
    transition: background 150ms ease;
  }

  .day:hover,
  .day.selected:not(.today) {
    background: var(--card);
  }

  .weekday {
    font-size: 9.5px;
    font-weight: 600;
    color: var(--text-tertiary);
  }

  .number {
    font-size: 17px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .past .number {
    color: var(--text-tertiary);
  }

  .today .weekday,
  .selected .number {
    color: var(--text);
  }

  .today .number {
    font-size: 20px;
    font-weight: 700;
    color: var(--accent);
  }

  .dot {
    width: 4px;
    height: 4px;
    margin-top: 1px;
    border-radius: 50%;
  }

  .dot.on {
    background: var(--text-tertiary);
  }

  .today .dot.on {
    background: var(--accent);
  }

  .events {
    margin-top: 10px;
  }
</style>
