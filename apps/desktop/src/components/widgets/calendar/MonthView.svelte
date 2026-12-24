<script lang="ts">
  import CaretLeft from 'phosphor-svelte/lib/CaretLeft';
  import CaretRight from 'phosphor-svelte/lib/CaretRight';
  import type { Snippet } from 'svelte';
  import {
    capitalized,
    dayAt,
    dayTitle,
    emptyText,
    firstWeekday,
    listOf,
    overlaps,
    type CalendarContext,
  } from '../../../lib/calendarEvents';
  import { i18n, t } from '../../../lib/i18n.svelte';
  import Empty from './Empty.svelte';
  import EventList from './EventList.svelte';

  let { context, notice, warning }: { context: CalendarContext; notice?: Snippet; warning: Snippet } = $props();

  /** Months that can be paged to with events. The core keeps the events of just these
   * (`DAYS_BEFORE` and `DAYS_AFTER` in src-tauri/src/calendar.rs); dates alone go on and on. */
  const MONTHS_BACK = 1;
  const MONTHS_AHEAD = 2;
  /** Rows that fit next to the month. */
  const MAX_ROWS = 6;

  /** The month on screen, in months from this one. */
  let page = $state(0);
  /** Midnight of the picked day; null follows today. */
  let picked = $state<number | null>(null);

  const { now, zone, events, showEvents } = $derived(context);
  const today = $derived(zone.midnight(now));
  /** Noon of the first day of the month on screen: clear of any daylight saving change. */
  const first = $derived.by(() => {
    const { year, month } = zone.fields(now);
    return Date.UTC(year, month - 1 + page, 1, 12);
  });
  const month = $derived(new Date(first).getUTCMonth());
  const weeks = $derived.by(() => {
    // Weekdays go from 1 for Monday to 7 for Sunday, as in `firstWeekday`.
    const weekday = new Date(first).getUTCDay() || 7;
    const lead = (weekday - firstWeekday() + 7) % 7;
    const length = new Date(Date.UTC(new Date(first).getUTCFullYear(), month + 1, 0)).getUTCDate();
    // The first of the month as an instant in the zone, from which the days are counted.
    const from = zone.midnight(now, Math.round((first - noonOf(now)) / 86_400_000));
    return Array.from({ length: Math.ceil((lead + length) / 7) }, (_, week) =>
      Array.from({ length: 7 }, (_, i) => {
        const day = dayAt(zone, from, week * 7 + i - lead);
        const { day: number, month: monthOfDay } = zone.fields(day.start);
        return { ...day, number, outside: monthOfDay !== month + 1, hasEvents: events.some((event) => overlaps(event, day)) };
      }),
    );
  });
  const selected = $derived(dayAt(zone, picked ?? today));
  const listed = $derived(listOf(selected, context));
  const title = $derived(
    capitalized(new Intl.DateTimeFormat(i18n.language, { month: 'long', timeZone: 'UTC' }).format(first)),
  );
  const year = $derived(new Date(first).getUTCFullYear());

  /** Noon UTC of the calendar day `time` falls on in the zone, so days can be counted. */
  function noonOf(time: number): number {
    const { year, month, day } = zone.fields(time);
    return Date.UTC(year, month - 1, day, 12);
  }

  function goToToday(): void {
    page = 0;
    picked = null;
  }
</script>

<section class:bare={!showEvents}>
  <div class="month">
    <header>
      <button class="title" title={t('calendar.backToToday')} onclick={goToToday}>{title} <span>{year}</span></button>
      {@render warning()}
      <button class="turn" title={t('calendar.previousMonth')} disabled={showEvents && page <= -MONTHS_BACK} onclick={() => page--}>
        <CaretLeft size={11} weight="bold" />
      </button>
      <button class="turn" title={t('calendar.nextMonth')} disabled={showEvents && page >= MONTHS_AHEAD} onclick={() => page++}>
        <CaretRight size={11} weight="bold" />
      </button>
    </header>
    <div class="grid">
      {#each weeks[1] as day (day.start)}
        <span class="weekday">{zone.format(day.start, { weekday: 'short' }, i18n.language).slice(0, 2)}</span>
      {/each}
      {#each weeks.flat() as day (day.start)}
        <button
          class="day"
          class:outside={day.outside}
          class:today={day.start === today}
          class:selected={day.start === selected.start}
          onclick={() => (picked = day.start === today ? null : day.start)}
        >
          {day.number}
          {#if day.hasEvents}<span class="dot"></span>{/if}
        </button>
      {/each}
    </div>
  </div>
  {#if showEvents}
    <div class="side">
      {#if notice}
        {@render notice()}
      {:else}
        <div class="listed">{dayTitle(selected, now, zone)}</div>
        {#if listed.length}
          <EventList {context} day={selected} events={listed} max={MAX_ROWS} />
        {:else}
          <Empty text={emptyText(selected, context)} />
        {/if}
      {/if}
    </div>
  {/if}
</section>

<style>
  section {
    display: flex;
    gap: 18px;
    width: 410px;
  }

  .bare {
    width: auto;
  }

  .month {
    flex: none;
    display: flex;
    flex-direction: column;
    width: 196px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 20px;
    padding-left: 6px;
  }

  .title {
    margin-right: auto;
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .title span {
    font-weight: 500;
    color: var(--text-tertiary);
  }

  .turn {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 10px;
    color: var(--text-secondary);
  }

  .turn:hover:not(:disabled) {
    background: var(--card);
    color: var(--text);
  }

  .turn:disabled {
    opacity: 0.35;
  }

  .grid {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    grid-template-rows: 14px;
    grid-auto-rows: 1fr;
    justify-items: center;
  }

  .weekday {
    font-size: 9.5px;
    font-weight: 600;
    line-height: 14px;
    color: var(--text-tertiary);
  }

  .day {
    position: relative;
    display: grid;
    place-items: center;
    align-self: center;
    width: 26px;
    height: 20px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary);
  }

  .day:hover {
    background: var(--card);
  }

  .outside {
    color: var(--text-tertiary);
    opacity: 0.6;
  }

  .selected {
    background: var(--card-raised);
    color: var(--text);
    opacity: 1;
  }

  .today {
    font-weight: 700;
    color: var(--accent);
  }

  .today.selected {
    background: var(--accent);
    color: white;
  }

  .dot {
    position: absolute;
    bottom: 1px;
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--accent);
  }

  .outside .dot {
    background: var(--text-tertiary);
  }

  .today.selected .dot {
    background: white;
  }

  .side {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .listed {
    flex: none;
    height: 20px;
    font-size: 12px;
    font-weight: 600;
    line-height: 20px;
    color: var(--text-secondary);
    white-space: nowrap;
  }
</style>
