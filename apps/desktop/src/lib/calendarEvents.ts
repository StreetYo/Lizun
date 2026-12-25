/** What the calendar's views share: which events a day has and how their times are worded. */
import type { CalendarEvent } from './calendar.svelte';
import { i18n, t, type MessageKey } from './i18n.svelte';
import type { ZonedTime } from './zonedTime';

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** The looks the calendar can have (`view` in src-tauri/src/calendar.rs). */
export type CalendarView = 'week' | 'month' | 'agenda' | 'day';

/** What every view is given. */
export interface CalendarContext {
  now: number;
  /** Days and times follow the system time zone the core reports, not the WebView's. */
  zone: ZonedTime;
  events: CalendarEvent[];
  /** Off, the views show the dates alone. */
  showEvents: boolean;
  /** Whether pointing at an event shows how far it is and its full title. */
  hints: boolean;
  /** Leave out the events that ended today. */
  hideEnded: boolean;
}

/** A day from midnight to midnight. */
export interface Day {
  start: number;
  end: number;
}

export function dayAt(zone: ZonedTime, time: number, addDays = 0): Day {
  return { start: zone.midnight(time, addDays), end: zone.midnight(time, addDays + 1) };
}

export function overlaps(event: CalendarEvent, { start, end }: Day): boolean {
  return event.end > event.start ? event.end > start && event.start < end : event.start >= start && event.start < end;
}

export function hasEnded(event: CalendarEvent, now: number): boolean {
  return !event.allDay && event.end <= now;
}

/** The events of a day in the order they are listed. Today lists what is still ahead first, then
 * what has ended, the latest first, so the rows that fit go to what matters next. */
export function listOf(day: Day, { events, now, hideEnded }: CalendarContext): CalendarEvent[] {
  const onDay = events.filter((event) => overlaps(event, day));
  if (now < day.start || now >= day.end) return onDay;
  const ahead = onDay.filter((event) => !hasEnded(event, now));
  if (hideEnded) return ahead;
  return [...ahead, ...onDay.filter((event) => hasEnded(event, now)).sort((a, b) => b.end - a.end)];
}

/** Why a day's list is empty: nothing on it, or nothing left of today. */
export function emptyText(day: Day, { events, now }: CalendarContext): string {
  if (now < day.start || now >= day.end) return t('calendar.noEvents');
  return t(events.some((event) => overlaps(event, day)) ? 'calendar.nothingElseToday' : 'calendar.nothingToday');
}

/** Feeds can list the same event more than once (free/busy feeds call every slot "Busy"), so a
 * repeat gets a count in its key: keys must differ or the list fails to render. */
export function keyed(events: CalendarEvent[]): { event: CalendarEvent; key: string }[] {
  const seen = new Map<string, number>();
  return events.map((event) => {
    const base = `${event.start}-${event.end}-${event.title}`;
    const repeat = seen.get(base) ?? 0;
    seen.set(base, repeat + 1);
    return { event, key: repeat ? `${base}-${repeat}` : base };
  });
}

/** When the event starts, as listed under `day`. */
export function timeLabel(event: CalendarEvent, day: Day, zone: ZonedTime): string {
  if (event.allDay || (event.start <= day.start && event.end >= day.end)) return t('calendar.allDay');
  const time = (at: number) => zone.format(at, { hour: 'numeric', minute: '2-digit' }, i18n.language);
  return event.start < day.start ? `–${time(event.end)}` : time(event.start);
}

/** `2 d 3 h`, `1 h 5 min`, `12 min`; rounded up for what is ahead, so it never says 0. Null
 * under a minute, which each phrase words on its own. */
function span(ms: number, ahead: boolean): string | null {
  if (ms < MINUTE) return null;
  const minutes = ahead ? Math.ceil(ms / MINUTE) : Math.floor(ms / MINUTE);
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor((minutes % 1440) / 60);
  const rest = minutes % 60;
  const unit = (key: 'days' | 'hours' | 'minutes', count: number) => count && t(`calendar.${key}`, { count });
  const parts = days
    ? [unit('days', days), unit('hours', hours)]
    : hours
      ? [unit('hours', hours), unit('minutes', rest)]
      : [t('calendar.minutes', { count: rest })];
  return parts.filter(Boolean).join(' ');
}

/** Whole days from today to the day of `at`, counted between midnights. */
function daysUntil(at: number, now: number, zone: ZonedTime): number {
  return Math.round((zone.midnight(at) - zone.midnight(now)) / DAY);
}

/** How far the event is from now, for the hint over its time. */
export function countdown(event: CalendarEvent, now: number, zone: ZonedTime): string {
  if (event.allDay) {
    if (event.start > now) {
      const ahead = daysUntil(event.start, now, zone);
      return ahead === 1 ? t('calendar.tomorrow') : t('calendar.inDays', { count: ahead });
    }
    if (event.end > now) return t('calendar.today');
    const ago = -daysUntil(event.end - 1, now, zone);
    return ago <= 1 ? t('calendar.yesterday') : t('calendar.daysAgo', { count: ago });
  }
  const phrase = (time: string | null, some: MessageKey, none: MessageKey) => (time ? t(some, { time }) : t(none));
  if (event.start > now) return phrase(span(event.start - now, true), 'calendar.startsIn', 'calendar.startsSoon');
  if (event.end > now) {
    return t('calendar.running', {
      started: phrase(span(now - event.start, false), 'calendar.startedAgo', 'calendar.justStarted'),
      ends: phrase(span(event.end - now, true), 'calendar.endsIn', 'calendar.endsSoon'),
    });
  }
  return phrase(span(now - event.end, false), 'calendar.endedAgo', 'calendar.justEnded');
}

/** `Today`, `Tomorrow` or `Fri, 27 December`, for the heading of a day in a list. */
export function dayTitle(day: Day, now: number, zone: ZonedTime): string {
  const ahead = daysUntil(day.start, now, zone);
  if (ahead === 0) return t('calendar.today');
  if (ahead === 1) return t('calendar.tomorrow');
  return capitalized(zone.format(day.start, { weekday: 'short', day: 'numeric', month: 'long' }, i18n.language));
}

export function capitalized(text: string): string {
  return text.charAt(0).toLocaleUpperCase(i18n.language) + text.slice(1);
}

/** Languages where two letters do not tell the weekdays apart: `Pz` is Sunday in Turkish, not `Pzt`. */
const THREE_LETTER_WEEKDAYS = ['pt', 'tr'];

/** The name of a weekday over a column of dates: `Mo`, `Pzt`. */
export function columnWeekday(at: number, zone: ZonedTime): string {
  const letters = THREE_LETTER_WEEKDAYS.includes(i18n.language) ? 3 : 2;
  return zone.format(at, { weekday: 'short' }, i18n.language).slice(0, letters);
}

/** The day a week starts on in the interface language, from 1 for Monday to 7 for Sunday. */
export function firstWeekday(): number {
  const locale = new Intl.Locale(i18n.language) as Intl.Locale & {
    getWeekInfo?: () => { firstDay: number };
    weekInfo?: { firstDay: number };
  };
  return (locale.getWeekInfo?.() ?? locale.weekInfo)?.firstDay ?? 1;
}
