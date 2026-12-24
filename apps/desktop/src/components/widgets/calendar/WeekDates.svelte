<script lang="ts">
  import { dayAt, firstWeekday, type CalendarContext } from '../../../lib/calendarEvents';
  import { i18n } from '../../../lib/i18n.svelte';
  import BigDate from './BigDate.svelte';

  /** The week while events are turned off: today's date over the days of this calendar week. */
  let { context }: { context: CalendarContext } = $props();

  const { now, zone } = $derived(context);
  const days = $derived.by(() => {
    const { year, month, day } = zone.fields(now);
    // Weekdays go from 1 for Monday to 7 for Sunday, as in `firstWeekday`.
    const weekday = new Date(Date.UTC(year, month - 1, day)).getUTCDay() || 7;
    const lead = (weekday - firstWeekday() + 7) % 7;
    return Array.from({ length: 7 }, (_, i) => {
      const { start } = dayAt(zone, now, i - lead);
      return {
        start,
        offset: i - lead,
        number: zone.fields(start).day,
        weekday: zone.format(start, { weekday: 'short' }, i18n.language).slice(0, 2),
      };
    });
  });
</script>

<section>
  <div class="date"><BigDate {context} /></div>
  <div class="week">
    {#each days as day (day.start)}
      <div class="day" class:today={day.offset === 0} class:past={day.offset < 0}>
        <span class="weekday">{day.weekday}</span>
        <span class="number">{day.number}</span>
      </div>
    {/each}
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    width: 290px;
    padding: 6px 0 4px;
  }

  .date {
    padding-left: 6px;
  }

  .week {
    display: grid;
    grid-template-columns: repeat(7, 38px);
    justify-content: space-between;
  }

  .day {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 7px 0 8px;
    border-radius: 12px;
    color: var(--text);
  }

  .weekday {
    font-size: 10.5px;
    font-weight: 600;
    line-height: 13px;
    color: var(--text-secondary);
  }

  .number {
    font-size: 17px;
    font-weight: 600;
    line-height: 20px;
    font-variant-numeric: tabular-nums;
  }

  .past,
  .past .weekday {
    color: var(--text-tertiary);
  }

  .today {
    background: var(--accent);
  }

  .today,
  .today .weekday {
    color: white;
  }
</style>
