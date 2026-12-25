/**
 * Reports what goes wrong in a widget to the island, for the AI agent that writes it (see
 * docs/adr/0014-ai-agents.md): errors, blocked requests and `console` messages. Also tells the
 * island what the page contains when it takes a picture of the widget.
 *
 * Lizun puts this script in front of the entry page of widgets installed from this computer;
 * widgets do not load it themselves. It is a classic script, so that it runs before anything
 * on the page: no imports or exports here.
 */
(() => {
  const MAX_TEXT = 2_000;
  const post = (message: Record<string, unknown>) => window.parent.postMessage({ __lizun: 1, ...message }, '*');
  const log = (level: 'error' | 'warn' | 'info' | 'start', text: string) =>
    post({ kind: 'log', level, text: text.slice(0, MAX_TEXT) });

  /** Addresses of the widget's files without the part that is the same for all of them. */
  const shorten = (text: string) => text.replaceAll(new URL('.', document.baseURI).href, '').replaceAll(location.origin, '');

  function describe(value: unknown): string {
    if (value instanceof Error) {
      const stack = value.stack ?? '';
      const title = `${value.name}: ${value.message}`;
      return shorten(stack.includes(value.message) ? stack : `${title}\n${stack}`);
    }
    if (typeof value === 'string') return value;
    if (value instanceof Element) return value.outerHTML.slice(0, 200);
    try {
      return JSON.stringify(value) ?? String(value);
    } catch {
      return String(value);
    }
  }

  window.addEventListener(
    'error',
    (event) => {
      const { target } = event;
      // A file that did not load; the event does not say why.
      if (target instanceof Element) {
        const address = target.getAttribute('src') ?? target.getAttribute('href') ?? '';
        log('error', `<${target.localName}> could not load ${address}`);
        return;
      }
      if (event.message === 'Script error.') {
        log('error', 'Script error. (load the script with type="module" to see what went wrong)');
        return;
      }
      const place = event.filename ? ` (${shorten(event.filename)}:${event.lineno}:${event.colno})` : '';
      const text = event.error instanceof Error ? describe(event.error) : event.message;
      // The stack of a syntax error does not say where it is.
      log('error', /:\d+:\d+/.test(text) ? text : `${text}${place}`);
    },
    true,
  );
  window.addEventListener('unhandledrejection', (event) => log('error', `Unhandled rejection: ${describe(event.reason)}`));
  document.addEventListener('securitypolicyviolation', (event) => {
    const what = event.blockedURI || 'something';
    log('error', `Blocked by the widget's Content Security Policy: ${what} (${event.effectiveDirective})`);
  });

  const levels = { error: 'error', warn: 'warn', info: 'info', log: 'info', debug: 'info' } as const;
  for (const [name, level] of Object.entries(levels) as [keyof typeof levels, 'error' | 'warn' | 'info'][]) {
    const original = console[name].bind(console);
    console[name] = (...values: unknown[]) => {
      original(...values);
      log(level, values.map(describe).join(' '));
    };
  }
  window.addEventListener('load', () => log('start', 'the page has loaded'));

  window.addEventListener('message', (event) => {
    if (event.source !== window.parent || event.data?.__lizun !== 1 || event.data.kind !== 'inspect') return;
    // Content that is cut off can hide in any element, not only in the page itself.
    const { scrollWidth, scrollHeight } = document.documentElement;
    let width = scrollWidth;
    let height = scrollHeight;
    for (const element of document.body?.querySelectorAll('*') ?? []) {
      const box = element.getBoundingClientRect();
      if (!box.width || !box.height || !element.checkVisibility({ opacityProperty: true })) continue;
      width = Math.max(width, box.right);
      height = Math.max(height, box.bottom);
    }
    post({ kind: 'contents', id: event.data.id, width, height, text: document.body?.innerText.slice(0, MAX_TEXT) ?? '' });
  });
})();
