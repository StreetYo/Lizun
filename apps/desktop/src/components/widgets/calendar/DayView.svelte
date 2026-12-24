<script lang="ts">
  import type { Snippet } from 'svelte';
  import { dayAt, emptyText, listOf, type CalendarContext } from '../../../lib/calendarEvents';
  import BigDate from './BigDate.svelte';
  import EventList from './EventList.svelte';

  let { context, notice, warning }: { context: CalendarContext; notice?: Snippet; warning: Snippet } = $props();

  /** Rows that fit under the date. */
  const MAX_ROWS = 3;

  const { now, zone } = $derived(context);
  const today = $derived(dayAt(zone, now));
  const listed = $derived(listOf(today, context));
</script>

<section class:bare={!context.showEvents}>
  <div class="date">
    <BigDate {context} />
    {@render warning()}
  </div>
  {#if notice}
    {@render notice()}
  {:else if listed.length}
    <EventList {context} day={today} events={listed} max={MAX_ROWS} />
  {:else if context.showEvents}
    <span class="nothing">{emptyText(today, context)}</span>
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 200px;
  }

  .bare {
    justify-content: center;
    width: max-content;
  }

  .bare .date {
    padding-top: 0;
  }

  .date {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-top: 6px;
  }

  .nothing {
    margin: 8px 0 0 2px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-tertiary);
  }
</style>
