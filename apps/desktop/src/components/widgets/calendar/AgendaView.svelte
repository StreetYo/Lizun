<script lang="ts">
  import type { Snippet } from 'svelte';
  import { dayAt, dayTitle, listOf, type CalendarContext } from '../../../lib/calendarEvents';
  import { t } from '../../../lib/i18n.svelte';
  import Empty from './Empty.svelte';
  import EventList from './EventList.svelte';

  let { context, notice, warning }: { context: CalendarContext; notice?: Snippet; warning: Snippet } = $props();

  /** The list covers this many days from today; it scrolls when they do not fit. */
  const DAYS = 30;

  const { now, zone } = $derived(context);
  const days = $derived(
    Array.from({ length: DAYS }, (_, i) => dayAt(zone, now, i))
      .map((day) => ({ ...day, listed: listOf(day, context) }))
      .filter((day) => day.listed.length),
  );

  let list = $state<HTMLElement>();
  let more = $state(false);

  function measure(): void {
    more = !!list && list.scrollTop + list.clientHeight < list.scrollHeight - 1;
  }

  $effect(() => {
    void days;
    measure();
  });

  /** The wheel scrolls the list, not the row of widgets behind it. */
  function wheel(event: WheelEvent): void {
    if (list && list.scrollHeight > list.clientHeight) event.stopPropagation();
  }
</script>

<section>
  <span class="warning">{@render warning()}</span>
  {#if notice}
    {@render notice()}
  {:else if days.length}
    <div class="list" class:more bind:this={list} onscroll={measure} onwheel={wheel}>
      {#each days as day (day.start)}
        <div class="day" class:today={day.start <= now}>{dayTitle(day, now, zone)}</div>
        <EventList {context} {day} events={day.listed} />
      {/each}
    </div>
  {:else}
    <Empty text={t('calendar.nothingSoon')} />
  {/if}
</section>

<style>
  section {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 270px;
    height: 164px;
  }

  .warning {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 1;
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .list.more {
    mask-image: linear-gradient(#000 calc(100% - 26px), transparent);
  }

  .day {
    margin: 8px 0 3px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .day:first-child {
    margin-top: 0;
  }

  .day.today {
    color: var(--accent);
  }
</style>
