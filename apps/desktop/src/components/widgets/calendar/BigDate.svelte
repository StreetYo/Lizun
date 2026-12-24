<script lang="ts">
  import { capitalized, type CalendarContext } from '../../../lib/calendarEvents';
  import { i18n } from '../../../lib/i18n.svelte';

  /** Today's date in large type. */
  let { context }: { context: CalendarContext } = $props();

  const { now, zone } = $derived(context);
  const weekday = $derived(capitalized(zone.format(now, { weekday: 'long' }, i18n.language)));
  const month = $derived(capitalized(zone.format(now, { month: 'long' }, i18n.language)));
</script>

<div>
  <span class="number">{zone.fields(now).day}</span>
  <span class="names">
    <span class="weekday">{weekday}</span>
    <span class="month">{month}</span>
  </span>
</div>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .number {
    font-size: 62px;
    font-weight: 700;
    letter-spacing: -0.04em;
    line-height: 0.95;
    font-variant-numeric: tabular-nums;
  }

  .names {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .weekday {
    font-size: 14px;
    font-weight: 600;
    color: var(--accent);
  }

  .month {
    font-size: 14px;
    font-weight: 500;
    color: var(--text-secondary);
  }
</style>
