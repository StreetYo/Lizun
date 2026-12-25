# Making a Lizun widget as an AI agent

This part is for you, the agent; the full documentation for widget authors follows it. Read both
before you write anything.

## How to work

1. **Settle what the widget shows.** One thing, readable at a glance. If the user left something
   open that you cannot decide well, such as which city or which account, make it a setting
   rather than a question where that works.
2. **Write it in a folder of its own**, for example next to the user's other projects. It needs no
   build step: plain HTML, CSS and JavaScript modules. Never write into
   `%APPDATA%\app.lizun.desktop`; `widget_install` copies the folder there.
3. **Install it** with `widget_install` and the absolute path of the folder. The first time the
   user is asked in the island at the top of the screen; tell them before you call. The call
   waits for the answer.
4. **Check it** with `widget_screenshot`, and with `widget_logs` when something is off. Look at the
   picture critically: is anything cut off, too small, too close to an edge, or empty?
5. **Change the files and install again** until it is right. Raise `version` when you hand over a
   version, not for every try. An update is installed at once as long as it asks for no new
   permission, site, program or address setting; otherwise the user is asked again, so think of
   everything the widget needs before the first install, and ask for nothing it does not need.
6. **Tell the user** what the widget does, what its settings are (Settings > Widgets) and where
   its folder is.

You cannot remove a widget, change its settings or enter a secret; ask the user to do it in Lizun.
Never put an API key into the widget's files: declare a `secret` setting and tell the user to fill
it in.

## A widget to start from

`manifest.json`:

```json
{
  "id": "local.water",
  "name": "Water",
  "version": "1.0.0",
  "description": "Counts the glasses of water you drink today",
  "width": 200,
  "permissions": ["storage"],
  "settings": [
    { "key": "goal", "type": "number", "label": "Glasses a day", "default": 8, "min": 1, "max": 20 }
  ],
  "locales": {
    "ru": {
      "name": "Вода",
      "description": "Считает выпитые за день стаканы воды",
      "settings": { "goal": { "label": "Стаканов в день" } }
    }
  }
}
```

`index.html`:

```html
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <link rel="stylesheet" href="/__sdk/lizun.css" />
    <link rel="stylesheet" href="./style.css" />
    <script type="module" src="./main.js"></script>
  </head>
  <body>
    <main class="lz-card">
      <div class="lz-secondary" id="label"></div>
      <div class="value"><span id="count">0</span><small id="goal"></small></div>
      <button class="lz-button" id="add"></button>
    </main>
  </body>
</html>
```

`style.css`:

```css
main {
  box-sizing: border-box;
  height: 100%;
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}

.value {
  font-size: 44px;
  font-weight: 700;
  letter-spacing: -0.03em;
  font-variant-numeric: tabular-nums;
}

.value small {
  margin-left: 6px;
  font-size: 15px;
  font-weight: 500;
  letter-spacing: 0;
  color: var(--lz-text-secondary);
}
```

`main.js`:

```js
import { island, language, ready, settings, storage } from '/__sdk/index.js';

const TEXTS = {
  en: { label: 'Water today', of: (goal) => `of ${goal}`, add: 'Add a glass' },
  ru: { label: 'Вода сегодня', of: (goal) => `из ${goal}`, add: 'Ещё стакан' },
};

const $ = (id) => document.getElementById(id);
const today = () => new Date().toDateString();

const context = await ready();
let texts = TEXTS[context.language] ?? TEXTS.en;
let options = context.settings;
let day = (await storage.get('day')) ?? { date: today(), count: 0 };

function render() {
  if (day.date !== today()) day = { date: today(), count: 0 };
  $('label').textContent = texts.label;
  $('count').textContent = day.count;
  $('goal').textContent = texts.of(options.goal);
  $('add').textContent = texts.add;
}

$('add').addEventListener('click', async () => {
  render(); // the day may have changed since
  day.count += 1;
  render();
  await storage.set('day', day);
});

settings.subscribe((next) => { options = next; render(); });
language.subscribe((next) => { texts = TEXTS[next] ?? TEXTS.en; render(); });
island.subscribe(({ open }) => { if (open) render(); });
render();
```

## What it should look like

- **The height is always 164 CSS pixels**; only `width` (120–640) is yours. Most widgets are 180 to
  320 wide. The page does not scroll by default; a list that may grow needs an element with
  `overflow-y: auto` and a fixed place.
- The island is black and so is the space around the widget; `lizun.css` makes the page
  transparent and sets the font. Use its variables: `--lz-text`, `--lz-text-secondary`,
  `--lz-text-tertiary`, `--lz-card`, `--lz-card-raised`, `--lz-accent`, `--lz-radius`, and its classes
  `lz-card`, `lz-title`, `lz-secondary`, `lz-button`. There is no light theme.
- One large thing, one or two small ones. No heading that repeats the widget's name, no
  gradients, no emoji as icons (draw a small inline SVG), nothing smaller than 11px.
- Show something for every state: loading, no data, no network, not set up yet. "Not set up"
  says in one short line what to fill in in Settings > Widgets.
- Write the texts in the user's language, and add English and any other language they use, see
  Languages below.

## What surprises people

- Scripts have to be files. Inline `<script>` and `onclick="..."` are blocked, and so is every
  library from a CDN: put its file into the widget's folder.
- Load scripts with `type="module"`. A classic script reports its errors only as "Script error."
- `<form>` never fires `submit`, because the frame is sandboxed: listen for `keydown` with Enter in
  the field, and for `click` on the button.
- `alert`, `confirm` and `prompt` do nothing. `localStorage`, cookies and IndexedDB throw: use
  `storage`.
- Do not use `<select>` or `<input type="date">`: their pop-ups can fall outside the island. Use
  buttons, or a setting in the manifest.
- `fetch` needs the site in `network` *and* CORS headers from the site. `network.request` from the
  SDK needs only the former, so prefer it for APIs.
- `location.reload()` and links that navigate the frame restart the widget. Open links with
  `links.open`.
- The page keeps running while the island is closed, and `visibilitychange` does not fire. Poll only
  while the island is open (`island.subscribe`), and refresh when it opens.
- Links, the clipboard and the keyboard work only from the user's click, so you cannot test them:
  tell the user what to try.
- The island may be open for only a few seconds at a time. Keep the last data in `storage` and show
  it at once while newer data loads.
