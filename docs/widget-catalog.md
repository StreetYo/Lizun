# Widget catalog

Widgets for Lizun that you can install. Each one lives in its own repository; this page only
lists them.

## Installing a widget

Open Settings > Library in Lizun and press Install on the widget's card. The card lists
everything the widget gets access to. Widgets from the library update by themselves, unless a
new version asks for more access; then the card offers the update.

A link from the table below works too: paste it in Settings > Library > Other sources. Lizun
checks the widget and shows its access, and installs it only after you confirm. The same link
updates a widget that is already installed; its settings and data are kept.

## Widgets

| Widget | What it does | Permissions | Link |
|---|---|---|---|
| Anki | Review flash cards: your Anki decks through AnkiConnect, or decks kept in the widget | `storage`, network `http://127.0.0.1:8765`, starts Anki | [Lizun-anki](https://github.com/StreetYo/Lizun-anki) |
| Habits | Daily habits with check-offs, streaks and the last week at a glance | `storage`, `activity` | [lizun-habits](https://github.com/StreetYo/lizun-habits) |
| IP location | Where the internet sees you: public IP, country, city and provider, to check a VPN | `storage`, `activity`, `clipboard:write`, network `ipwho.is`, `ipapi.co`, `ipinfo.io`, `api6.ipify.org` | [lizun-ip-location](https://github.com/StreetYo/lizun-ip-location) |
| Lyrics | Synced lyrics of the current track from LRCLIB; click a line to jump to it | `media:read`, `media:control`, `storage`, network `lrclib.net` | [lizun-lyrics](https://github.com/StreetYo/lizun-lyrics) |
| Notepad | A note you can write and edit right in the island | `storage` | [lizun-notepad](https://github.com/StreetYo/lizun-notepad) |
| Pomodoro | Focus and break timer with the countdown in the closed island; can pause music on breaks | `storage`, `activity`, `media:read`, `media:control` | [lizun-pomodoro](https://github.com/StreetYo/lizun-pomodoro) |
| System monitor | Processor, graphics, memory, disk, network and battery load; temperatures from LibreHardwareMonitor | `system`, `activity`, network `http://localhost:8085` | [lizun-system-monitor](https://github.com/StreetYo/lizun-system-monitor) |
| Translator | Translate text between languages with Google Translate, DeepL (your key) or MyMemory; detects the language, copies the result | `storage`, `clipboard:write`, network `translate.googleapis.com`, `api-free.deepl.com`, `api.deepl.com`, `api.mymemory.translated.net` | [lizun-translator](https://github.com/StreetYo/lizun-translator) |
| Weather | Current weather and the next hours from Open-Meteo, for a city you pick | `storage`, `activity`, network `api.open-meteo.com`, `geocoding-api.open-meteo.com` | [lizun-weather](https://github.com/StreetYo/lizun-weather) |

Permissions: `storage` keeps the widget's data on this computer, `media:read` and
`media:control` see and control what is playing, `activity` shows something in the closed
island, `system` sees how busy the computer is, `links` opens links in the browser and
`clipboard:write` copies text, the last two only when you click the widget. A widget may also
reach the network, only the sites its manifest lists and the addresses you enter in its
settings, and start programs its manifest names; Lizun shows them before installing.

## Adding your widget

1. Write the widget as described in [Writing a Lizun widget](widgets.md) and put it in a public
   GitHub repository, with `manifest.json` at the root.
2. Make sure it installs from the repository link and works in English (translations are
   welcome).
3. Its README says what the widget does and why it needs each permission and network site.
4. Add one row to the table above, in alphabetical order.
5. Run `node scripts/widget-catalog.mjs --add owner/repo`, which adds the widget to
   `site/widgets/catalog.json`, the list the library in the app shows. A picture for its card is
   optional: `site/media/w-<name>.jpg`, 640×378, where `<name>` is the last part of the widget's
   id.
6. Open a pull request with both changes.

The list pins every widget to a commit, so users get exactly what was reviewed. To publish a new
version, raise `version` in the widget's manifest, push it, run `node scripts/widget-catalog.mjs`
and open a pull request with the changed list. Why it works this way is in
[ADR 0013](adr/0013-widget-library.md).

A widget is removed from the list when it stops installing or does something its README does not
say.
