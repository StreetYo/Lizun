# ADR 0015: AI agents tell when they are done or need the user

Status: accepted (2026-12-25). Builds on [ADR 0014](0014-ai-agents.md).

## Context

An AI agent works for minutes at a time while the user does something else. When it is done, or
waits for a permission, the user finds out by looking at its window now and then. The island is
always in view and has a pair of eyes that react to things.

## Decision

- **The mini island says it**: "Claude Code is done · lizun" next to the eyes, which are glad when
  the agent is done, startled when it needs the user and sad when an error stopped it. The name of
  the folder tells sessions apart. This stays for 7 to 15 seconds, or until a user who is away comes
  back. Then a blue dot is left, and the open island has the notice in its header until it closes.
  A click on it brings the agent's window to the front.
- **Hooks send it, not the model.** Claude Code and Codex both have hooks that call a tool of an MCP
  server they are connected to (`mcp_tool`). So the notices need no script, no second address and no
  second copy of the key: the hook names the server `lizun`, the tool `agent_notice` and three fields
  of the event. A model that has to remember to call a tool forgets it.
- **The prompt from the settings sets the hooks up**, for the end of a turn, an error (Claude Code
  only) and the wait for a permission. It does so only while "Notices from agents" is on.
- **Nothing while the user looks at the agent.** Lizun looks up which process opened the connection and
  which of its ancestors has a window: the terminal, the editor or the agent's own app. If that program
  is in front, only eyes that are out anyway react. A notice is also taken back as soon as the
  user goes to that program.
- **Lizun gets the event, the folder and the session's id, nothing else.** The hooks could pass on the
  agent's last message, but it may hold anything, and the mini island is in view of everyone who
  sees the screen. The folder's path is cut to its name on arrival. Nothing is saved.
- **One notice per session**, twenty at most, the latest first.
- **The answer is an empty JSON object.** An agent reads a hook's answer as an instruction, for example
  to go on working or to allow a command. Lizun never gives one.

## Alternatives considered

| Option | Why not |
|---|---|
| HTTP hooks | Claude Code has them, Codex does not. They would carry the key a second time, in another file. |
| A command as the hook | A program or a script for each agent and shell, started at the end of every turn. |
| The model calls the tool when it is done | It forgets, and it cannot do so when an error stops it or a permission is missing. |
| Codex's `notify` setting | Runs only at the end of a turn, holds one program, and may already be in use. |
| Windows notifications | The agents can already send those; the point is the island. |
| Leave out short turns | Lizun would have to follow when each turn starts. Whether the user is looking says more. |

## Consequences

- Agents connected before this was there do not have the hooks. How they learn of them is in
  [ADR 0016](0016-agents-and-updates.md).
- Codex runs new hooks only after the user has reviewed them with `/hooks`; the prompt has the agent
  say so.
- While Lizun is not running, the hooks fail. Neither agent stops for that, but Claude Code may show a
  line about it at the end of a turn.
- The window is found for terminals that start the shell themselves, for editors and for apps. For a
  shell started from Explorer that Windows hands to the terminal it is not, and the notice then comes
  even when the terminal is in front.
- One program counts as one window: with another tab or another session of the same terminal in front
  there is no notice.
- Claude Code reports the wait for a permission about six seconds after asking, and not at all when it
  is answered sooner.
