<script lang="ts">
  import CalendarBlank from 'phosphor-svelte/lib/CalendarBlank';
  import CircleNotch from 'phosphor-svelte/lib/CircleNotch';
  import Warning from 'phosphor-svelte/lib/Warning';
  import { calendar } from '../../lib/calendar.svelte';
  import type { CalendarContext, CalendarView } from '../../lib/calendarEvents';
  import { t } from '../../lib/i18n.svelte';
  import { invoke } from '../../lib/platform';
  import { ui } from '../../lib/ui.svelte';
  import { widgetSettings } from '../../lib/widgets/settings.svelte';
  import { ZonedTime } from '../../lib/zonedTime';
  import AgendaView from './calendar/AgendaView.svelte';
  import DayView from './calendar/DayView.svelte';
  import MonthView from './calendar/MonthView.svelte';
  import WeekDates from './calendar/WeekDates.svelte';
  import WeekView from './calendar/WeekView.svelte';

  const VIEWS = { week: WeekView, month: MonthView, agenda: AgendaView, day: DayView };
  /** The same looks without events. A list of events would be empty, so it becomes today's date. */
  const DATES = { week: WeekDates, month: MonthView, agenda: DayView, day: DayView };

  let now = $state(Date.now());
  /** When the island last opened; each time starts the view over at today. */
  let opened = $state(0);

  // The clock moves on only while the island is open. Opening it also goes back to today, and
  // asking the core again brings a stale feed or a changed time zone up to date.
  $effect(() => {
    if (!ui.expanded) return;
    now = opened = Date.now();
    void calendar.refresh();
    const timer = setInterval(() => {
      now = Date.now();
      void calendar.refresh();
    }, 30_000);
    return () => clearInterval(timer);
  });

  const zone = $derived(new ZonedTime(calendar.snapshot.timeZone));
  const settings = $derived(widgetSettings.values['builtin:calendar']);
  const showEvents = $derived(settings?.events !== false);
  const View = $derived.by(() => {
    const views = showEvents ? VIEWS : DATES;
    return views[settings?.view as CalendarView] ?? views.week;
  });
  const context: CalendarContext = $derived({
    now,
    zone,
    events: showEvents ? calendar.snapshot.events : [],
    showEvents,
    hints: settings?.hints === true,
    hideEnded: settings?.endedToday === 'hide',
  });

  /** Until a calendar is set and read, the views show why there are no events in their place. */
  const firstLoad = $derived(calendar.snapshot.updatedAt === null);
  const waiting = $derived(showEvents && (!calendar.snapshot.configured || firstLoad));

  function openSettings(): void {
    invoke('settings_open', { section: 'calendar' }).catch((err) => console.warn('settings', err));
  }
</script>

{#snippet warning()}
  {#if showEvents && calendar.snapshot.error && !firstLoad}
    <span class="stale" title={calendar.snapshot.error}><Warning size={13} weight="fill" /></span>
  {/if}
{/snippet}

{#snippet notice()}
  {#if !calendar.snapshot.configured}
    <button class="notice action" onclick={openSettings} title={t('calendar.settingsPath')}>
      <CalendarBlank size={18} weight="fill" />
      <span>{t('calendar.addSource')}</span>
      <span class="hint">{t('calendar.inSettings')}</span>
    </button>
  {:else if calendar.snapshot.error}
    <div class="notice error">
      <Warning size={18} weight="fill" />
      <span class="hint">{calendar.snapshot.error}</span>
    </div>
  {:else}
    <div class="notice">
      <span class="spin"><CircleNotch size={18} weight="bold" /></span>
      <span>{t('calendar.loading')}</span>
    </div>
  {/if}
{/snippet}

{#key opened}
  <View {context} {warning} notice={waiting ? notice : undefined} />
{/key}

<style>
  .stale {
    align-self: flex-start;
    display: inline-flex;
    color: var(--text-tertiary);
  }

  .notice {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    max-width: 260px;
    font-size: 14px;
    font-weight: 500;
    color: var(--text-secondary);
    text-align: center;
  }

  .notice.action:hover {
    color: var(--text);
  }

  .hint {
    font-size: 12px;
    color: var(--text-tertiary);
  }

  .error .hint {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
  }

  .spin {
    display: flex;
    animation: spin 900ms linear infinite;
  }

  @keyframes spin {
    to {
      rotate: 360deg;
    }
  }
</style>
