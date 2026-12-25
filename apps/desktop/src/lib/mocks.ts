/** Fake backend for previewing the island in a plain browser. */

import type { AgentNotice } from './agents.svelte';
import { isNear, MOUSE_NEAR, type MouseZone } from './makeWay';

function sampleArtwork(): string {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 160;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, 160);
  sky.addColorStop(0, '#5aa4d6');
  sky.addColorStop(1, '#e8c79a');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 160, 160);
  ctx.fillStyle = '#1b1b24';
  ctx.beginPath();
  ctx.ellipse(80, 112, 34, 30, 0, 0, Math.PI * 2);
  ctx.ellipse(80, 72, 22, 20, 0, 0, Math.PI * 2);
  ctx.fill();
  return canvas.toDataURL('image/png');
}

const startedAt = Date.now();
let mockPreferences: unknown = {
  language: 'system',
  islandVisibility: 'always',
  miniIslandShape: 'notch',
  floatingPanel: false,
  eyesOnly: true,
  idleEyes: true,
  eyeMoods: true,
  autoHideDelayMs: 1000,
  showOnMediaChange: true,
  showOnEyeMoods: true,
  openDelayMs: 100,
  makeWay: true,
  makeWayDistance: 80,
  browserMedia: true,
  browserMediaPort: 6869,
  agents: false,
  agentPort: 6870,
  agentNotices: true,
  widgets: [],
  clipboardHistory: true,
  clipboardText: true,
  clipboardPictures: true,
  clipboardFiles: true,
  clipboardLifetimeHours: 24,
  clipboardLimitEnabled: true,
  clipboardLimit: 50,
  autoUpdate: true,
};

/** Clipboard history for the preview: texts of several lengths and a picture with no file. */
let mockClipboard = [
  {
    id: 6,
    copiedAt: startedAt - 5_000,
    kind: 'files',
    files: [
      { path: 'C:\\Users\\you\\Pictures\\beach.jpg', folder: false, missing: false },
      { path: 'C:\\Users\\you\\Documents\\report.pdf', folder: false, missing: false },
      { path: 'C:\\Users\\you\\Projects', folder: true, missing: false },
      { path: 'C:\\Users\\you\\notes.txt', folder: false, missing: false },
    ],
    count: 7,
  },
  {
    id: 5,
    copiedAt: startedAt - 60_000,
    kind: 'files',
    files: [{ path: 'C:\\Users\\you\\Downloads\\setup.exe', folder: false, missing: false }],
    count: 1,
  },
  { id: 4, copiedAt: startedAt - 20_000, kind: 'text', text: 'npm run build -- --watch', cut: false },
  { id: 3, copiedAt: startedAt - 7 * 60_000, kind: 'picture', path: '', width: 1920, height: 1080 },
  {
    id: 2,
    copiedAt: startedAt - 3 * 3_600_000,
    kind: 'text',
    text: 'Hi Alex,\n\nThanks for the notes from yesterday. I went through the design review comments and updated the mockups; the new version is in the shared folder.',
    cut: true,
  },
  { id: 1, copiedAt: startedAt - 26 * 3_600_000, kind: 'text', text: 'https://github.com/lizun-app/lizun', cut: false },
];

/** Widgets the preview lists; empty, but a test can push manifests into it. */
export const mockWidgets: { id: string; settings: { key: string; default: unknown }[] }[] = [];
const mockWidgetSettings: Record<string, Record<string, unknown>> = {};
/** Mirrors `settings()` in src-tauri/src/calendar.rs. */
const mockBuiltInSettings = {
  'builtin:calendar': [
    { key: 'icsUrl', type: 'text', label: 'Calendar link or file', description: 'The secret iCal address of a Google, Outlook or iCloud calendar, or the path to an .ics file. It stays on this computer.', default: '', maxLength: 500, placeholder: 'https://…/basic.ics or C:\\…\\calendar.ics', file: { name: 'Calendar', extensions: ['ics'] } },
    { key: 'events', type: 'toggle', label: 'Show events', description: 'Turn off for the dates alone.', default: true },
    { key: 'view', type: 'select', label: 'View', description: 'How the calendar looks in the island.', default: 'week', options: [{ value: 'week', label: 'Week' }, { value: 'month', label: 'Month' }, { value: 'agenda', label: 'Upcoming events' }, { value: 'day', label: 'Today only' }] },
    { key: 'hints', type: 'toggle', label: 'Hints on hover', description: "Point at an event's time to see how long until it starts or ends, and at its name to see it in full.", default: false },
    { key: 'endedToday', type: 'select', label: 'Events that ended today', description: 'Earlier days always show their events, dimmed.', default: 'dim', options: [{ value: 'dim', label: 'Show dimmed' }, { value: 'hide', label: 'Hide' }] },
    { key: 'refreshMinutes', type: 'number', label: 'Refresh every', description: 'Google updates the feed itself only every few hours. Files are read again as soon as they change.', default: 15, min: 5, max: 240, step: 5, unit: 'min' },
  ],
};

/** Events of the week around today for the preview: a meeting now, one later, an all-day one. */
function mockCalendar(): unknown {
  const at = (days: number, hours: number, minutes = 0) => {
    const date = new Date();
    date.setDate(date.getDate() + days);
    date.setHours(hours, minutes, 0, 0);
    return date.getTime();
  };
  const hour = new Date().getHours();
  const events = [
    { title: 'Conference', location: '', start: at(0, 0), end: at(1, 0), allDay: true },
    { title: 'Design review', location: 'Room 4', start: at(0, hour), end: at(0, hour + 1), allDay: false },
    { title: 'Lunch with Alex', location: '', start: at(0, hour + 2), end: at(0, hour + 3), allDay: false },
    { title: 'Weekly planning', location: '', start: at(1, 10), end: at(1, 11), allDay: false },
    { title: 'Dentist', location: '', start: at(3, 16, 30), end: at(3, 17), allDay: false },
    { title: 'Flight to Lisbon', location: 'Terminal 2', start: at(9, 7, 40), end: at(9, 12), allDay: false },
    { title: 'Quarterly review with the whole product team', location: '', start: at(9, 15), end: at(9, 16), allDay: false },
  ];
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return { configured: true, loading: false, events, error: null, updatedAt: Date.now(), timeZone };
}
/** An agent's question whether it may install a widget. */
/** `?notice=done`, `waiting`, `failed` or `news`, or several with commas, shows what agents said. */
function mockNotices(): AgentNotice[] {
  const events = new URLSearchParams(location.search).get('notice')?.split(',') ?? [];
  return events.map((event, index) => ({
    id: events.length - index,
    agent: index % 2 ? 'Codex' : 'Claude Code',
    event: event as AgentNotice['event'],
    detail: event === 'news' ? 'уведомления' : index % 2 ? 'lizun-widgets' : 'lizun',
    at: Date.now() - index * 60_000,
  }));
}

const MOCK_QUESTION = {
  agent: 'Claude Code',
  token: 1,
  manifest: {
    id: 'local.tea',
    name: 'Tea timer',
    version: '1.0.0',
    author: '',
    description: 'Counts down while your tea brews and tells you when it is ready',
    entry: 'index.html',
    width: 220,
    permissions: ['storage', 'activity'],
    network: ['https://api.example.com'],
    settings: [],
    source: 'user',
  },
  origin: 'C:\\Users\\you\\Projects\\tea-timer',
  replaces: null,
  previousSource: null,
  sourceChanged: false,
};
let mockPending: { id: string } & Record<string, unknown> | null = null;
/** Widget storage by `<widget id>/<key>`, as JSON text. */
const mockWidgetData = new Map<string, string>();

function mockSettingsOf(widgetId: string): Record<string, unknown> {
  const builtIn = mockBuiltInSettings[widgetId as keyof typeof mockBuiltInSettings] as { key: string; default: unknown }[] | undefined;
  const settings = builtIn ?? mockWidgets.find((w) => w.id === widgetId)?.settings ?? [];
  const defaults = Object.fromEntries(settings.map((s) => [s.key, s.default]));
  return { ...defaults, ...mockWidgetSettings[widgetId] };
}

/** The library as the website serves it. */
async function mockLibrary(): Promise<{ repository: string; picture: string | null; manifest: { id: string } & Record<string, unknown> }[]> {
  const { default: catalog } = await import('../../../../site/widgets/catalog.json');
  return catalog.widgets.map(({ repository, picture, manifest }) => ({
    repository,
    picture: picture ? `https://streetyo.github.io/Lizun/${picture}` : null,
    manifest,
  }));
}

/** Like src-tauri/src/make_way.rs, for the mouse in this page. */
let mouseZone: MouseZone | null = null;
window.addEventListener('pointermove', ({ clientX, clientY }) => {
  if (mouseZone) window.dispatchEvent(new CustomEvent(MOUSE_NEAR, { detail: isNear(mouseZone, clientX, clientY) }));
});

export async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  switch (command) {
    case 'preferences_get':
      return mockPreferences as T;
    case 'preferences_set':
      mockPreferences = args?.preferences;
      return mockPreferences as T;
    case 'i18n_system_language':
      return navigator.language.split('-')[0] as T;
    case 'media_snapshot':
      // `?idle` leaves the island with nothing to show.
      if (new URLSearchParams(location.search).has('idle')) return null as T;
      return {
        sourceApp: 'Spotify.exe',
        title: 'My Seaside Morning – Vintage Jazz',
        artist: 'Easy Cat Jazz',
        album: 'Mornings',
        playing: true,
        positionMs: 78_000,
        durationMs: 244_000,
        positionSampledAt: startedAt,
        artworkKey: 'mock',
        canToggle: true,
        canNext: true,
        canPrevious: true,
        canSeek: true,
      } as T;
    case 'media_artwork':
      return sampleArtwork() as T;
    case 'media_players':
      return [
        { key: 'browser:1:7:0', sourceApp: 'youtube.com', title: 'Sample video', artist: 'Channel', playing: false, shown: false },
        { key: 'system:Spotify.exe', sourceApp: 'Spotify.exe', title: 'My Seaside Morning – Vintage Jazz', artist: 'Easy Cat Jazz', playing: true, shown: true },
      ] as T;
    case 'widgets_list':
    case 'widgets_reload':
      return mockWidgets as T;
    case 'widget_settings_built_in':
      return mockBuiltInSettings as T;
    case 'widget_settings_all':
      return Object.fromEntries(
        [...Object.keys(mockBuiltInSettings), ...mockWidgets.map((w) => w.id)].map((id) => [id, mockSettingsOf(id)]),
      ) as T;
    case 'calendar_snapshot':
      return mockCalendar() as T;
    case 'widget_settings_set': {
      const { widgetId, key, value } = args as { widgetId: string; key: string; value: unknown };
      mockWidgetSettings[widgetId] = { ...mockWidgetSettings[widgetId], [key]: value };
      return mockSettingsOf(widgetId) as T;
    }
    case 'widget_settings_reset':
      delete mockWidgetSettings[(args as { widgetId: string }).widgetId];
      return mockSettingsOf((args as { widgetId: string }).widgetId) as T;
    case 'widgets_install_prepare': {
      // A link or path with "fail" in it shows the error path.
      const source = args?.source as { id?: string; url?: string; path?: string };
      await new Promise((resolve) => setTimeout(resolve, 900));
      const listed = source.id && (await mockLibrary()).find((widget) => widget.manifest.id === source.id);
      if (listed) {
        mockPending = { ...listed.manifest, source: 'user' };
        return { token: 1, manifest: mockPending, origin: listed.repository, replaces: null, previousSource: null, sourceChanged: false } as T;
      }
      if ((source.url ?? source.path ?? '').includes('fail')) {
        throw 'The manifest is invalid: unknown permission "files:write"';
      }
      mockPending = {
        id: 'com.example.clock',
        name: 'World Clock',
        version: '1.2.0',
        author: 'Example',
        description: 'Time in the cities you choose',
        entry: 'index.html',
        width: 240,
        permissions: ['storage', 'activity'],
        network: ['https://worldtimeapi.org'],
        settings: [],
        source: 'user',
      };
      const replaces = mockWidgets.find((w) => w.id === mockPending!.id) as { version?: string } | undefined;
      // The installed clock came from GitHub, so installing it from a file shows the warning.
      const previousSource = replaces ? 'github.com/example/clock' : null;
      return {
        token: 1,
        manifest: mockPending,
        origin: source.url ?? source.path,
        replaces: replaces?.version ?? null,
        previousSource,
        sourceChanged: previousSource !== null && !source.url,
      } as T;
    }
    case 'widget_library':
      return {
        widgets: (await mockLibrary()).map((widget) => {
          const installed = mockWidgets.some((other) => other.id === widget.manifest.id);
          return { ...widget, state: installed ? 'installed' : 'available', asksForMore: false };
        }),
        error: null,
      } as T;
    case 'update_status':
      return { supported: true, stage: 'idle', version: null, percent: null, checkedAt: startedAt, error: null } as T;
    case 'widgets_install_confirm': {
      const index = mockWidgets.findIndex((w) => w.id === mockPending?.id);
      if (mockPending) mockWidgets.splice(index < 0 ? mockWidgets.length : index, index < 0 ? 0 : 1, mockPending as never);
      mockPending = null;
      return mockWidgets as T;
    }
    case 'widgets_install_cancel':
      mockPending = null;
      return undefined as T;
    case 'widgets_uninstall':
      mockWidgets.splice(mockWidgets.findIndex((w) => w.id === (args as { id: string }).id), 1);
      return mockWidgets as T;
    case 'app_info':
      return { version: 'preview', widgetsDir: null } as T;
    case 'clipboard_history':
      return mockClipboard as T;
    case 'clipboard_copy':
      return undefined as T;
    case 'clipboard_remove':
      mockClipboard = mockClipboard.filter((entry) => entry.id !== (args as { id: number }).id);
      return undefined as T;
    case 'clipboard_clear':
      mockClipboard = [];
      return undefined as T;
    case 'hotkeys_check':
      return (args as { shortcut: string }).shortcut as T;
    case 'hotkeys_status':
      return [] as T;
    case 'browser_media_status':
      return { enabled: true, port: 6869, listening: true, error: null, browsers: [] } as T;
    case 'island_watch_mouse':
      mouseZone = args?.zone as MouseZone | null;
      return undefined as T;
    case 'agents_status':
      return { enabled: true, port: 6870, listening: true, error: null, agents: [{ name: 'Claude Code', at: startedAt, missing: ['notices'] }, { name: 'Codex', at: null, missing: [] }] } as T;
    case 'agents_notices': {
      const notices = mockNotices();
      return { notices, latest: notices[0] ?? null } as T;
    }
    case 'agents_question':
      // `?ask` shows an agent's question in the island.
      return (new URLSearchParams(location.search).has('ask') ? MOCK_QUESTION : null) as T;
    case 'widget_storage_get':
      return (mockWidgetData.get(`${args?.widgetId}/${args?.key}`) ?? null) as T;
    case 'widget_storage_set':
      mockWidgetData.set(`${args?.widgetId}/${args?.key}`, String(args?.value));
      return undefined as T;
    case 'widget_storage_remove':
      mockWidgetData.delete(`${args?.widgetId}/${args?.key}`);
      return undefined as T;
    case 'widget_network_request':
      throw new Error('no network in the browser preview');
    default:
      return undefined as T;
  }
}
