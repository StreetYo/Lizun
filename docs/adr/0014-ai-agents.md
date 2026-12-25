# ADR 0014: AI agents make widgets through a local MCP server

Status: accepted (2026-12-25). Builds on [ADR 0005](0005-installing-widgets.md).

## Context

Writing a widget takes a folder with web files and a manifest, which AI agents such as Claude Code
and Codex do well. But an agent does not know the format, has no way to install what it wrote, and
cannot see the result: the user had to carry the folder into the settings, look at the widget and
describe what was wrong. Most users of these agents could have a widget of their own by asking
for one, if the agent could do the rest.

## Decision

- **Lizun runs an MCP server** at `http://127.0.0.1:6870/mcp`. The Model Context Protocol is what
  the agents already speak. The server is written by hand (`src-tauri/src/agents`): it needs one
  endpoint that answers JSON with JSON, which is a few hundred lines, against an asynchronous web
  framework and an SDK in the program. It answers both the current protocol (2026-07-28), in which
  every request stands alone, and the earlier versions with `initialize`, and keeps no sessions,
  so agents do not notice when Lizun restarts for an update.
- **Off until the user turns it on** in Settings > AI agents. Every request needs a key, 32 random
  bytes in `agent-key` in Lizun's folder. Requests with an `Origin` or with another `Host` than the
  server's own are refused, so web pages cannot reach it even if they learn the key. "New key"
  locks every agent out. Widgets cannot reach the port either.
- **A prompt connects the agent.** The settings copy a prompt with the address, the key and what to
  do in Claude Code, Codex or any other agent; the user pastes it and the agent sets itself up. The
  copy is marked so that clipboard histories leave it out, and the window shows the prompt without
  the key.
- **Five tools, for widgets only.** `widget_guide` hands out the documentation with an introduction
  for agents, `widget_install` installs a folder or an archive, `widget_logs` returns what a widget
  has reported, `widget_screenshot` returns a picture of it, `widget_list` names the widgets. No
  tool changes settings, reads secrets, runs anything or removes a widget.
- **The user agrees in the island.** An agent's first install of a widget shows the same facts as the
  settings do: who asks, the name, the access and the folder. It also asks when a new version wants
  more access, by the rule library updates follow (ADR 0013), and when the widget would replace one
  from another source, which deletes that one's settings and data. Other new versions of a widget
  from this computer go in at once, or the user would be asked at every try. The buttons work only
  after the question has been there for a moment, so a click meant for something else does not
  answer it.
- **The question outlives the call.** Clients give up on a call after about a minute, so the call
  answers "not yet" after 50 seconds and the agent calls again; the question stays for ten minutes.
  There is one question at a time, and after a "no" the same widget is not asked about for 30
  seconds.
- **Agents see only widgets made on this computer.** Messages and pictures may show what the user
  keeps in a widget, so for widgets from the library or from GitHub an agent gets the name and the
  version, nothing else.
- **A script reports errors.** Lizun puts `/__sdk/reporter.js` in front of the entry page of widgets
  made on this computer. It passes on errors, blocked requests and `console` messages; the core adds
  missing files and refused SDK calls. The last hundred messages stay in memory.
- **Pictures do not disturb the user.** The widget is drawn where it always is. With the island
  closed, the panel is laid out for that moment below the part of the window that reaches the
  screen: the window's region, which passes clicks through to other windows, clips drawing too.
  WebView2 takes the picture of the page and the core cuts the widget out. If the user is in another
  tab of the island, the agent is asked to try later.

## Alternatives considered

| Option | Why not |
|---|---|
| A separate program that agents start and talk to over stdin and stdout | A running copy keeps its file locked, which stops Lizun's silent updates, and it would need its own channel to Lizun. |
| Agents write into the widgets folder | No question to the user, no check before the widget runs, no errors and no picture. |
| No key, since only local programs can connect | Every program and every browser extension with access to localhost could install widgets. |
| Asking at every install | An agent installs ten versions while it works; people would stop reading the question. |
| A hidden second window for pictures | The widget would run twice, with two copies writing to the same storage, and it would not be the state the user sees. |
| Asking the browser for a picture of the widget's part of the page | The page visibly jumps to that part while the picture is taken. |

## Consequences

- An agent with the key can replace a widget from this computer with one that does something else
  with the same access. It already runs programs as the user, so the key gives it nothing it could
  not do by itself; the access the user agreed to still holds.
- The guide for agents is part of the program, so it always matches the running version. Changes to
  the SDK or the manifest have to go into `docs/widgets.md`; what trips agents up goes into
  `docs/widgets-for-agents.md`.
- Agents pick up a new MCP server when they start, so the prompt has them ask for a restart.
- Links, the clipboard and the keyboard need the user's click, so an agent cannot test them.
- Messages from an agent and moods of the eyes use the same connection since
  [ADR 0015](0015-notices-from-agents.md). Answering an agent's own questions from the island can
  follow.
