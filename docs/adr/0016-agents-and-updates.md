# ADR 0016: Connected AI agents learn what a new version of Lizun can do

Status: accepted (2026-12-25). Builds on [ADR 0014](0014-ai-agents.md) and
[ADR 0015](0015-notices-from-agents.md).

## Context

Lizun updates itself in the background. An agent that was connected before does not hear of it, and
neither does the user. How much that matters depends on where a thing lives:

- Tools, the guide and the server's instructions come from the running Lizun. Every new session of an
  agent has the current ones.
- What the prompt had the agent write into its own configuration, such as the hooks behind the
  notices, stays as it was. An agent connected before the notices never sends one.
- A session that is open while Lizun updates goes on with the tools and instructions it started with.
  Claude Code 2.1.358 does not ask for them again, not even when the server's answer said that they
  are good for three seconds.

## Decision

- **Lizun knows what each agent has set up.** Everything that needs a part in the agent's configuration
  is a feature with an id (`src-tauri/src/agents/setup.rs`). The address in the prompt carries the ids
  it sets up: `http://127.0.0.1:6870/mcp?has=notices`. An agent that comes without one was connected
  by an earlier version. Lizun keeps this by the agent's name in `agents.json`.
- **One tool hands out the steps: `agent_setup`.** Its name stays the same, and its answer comes from the
  running version, so an open session gets the current steps too. The agent calls it again with the
  ids it has set up, or that the user does not want, and is not asked about them any more. A call from
  a hook shows by itself that the hooks are there.
- **The user is told once, by Lizun.** When a session of an agent that lacks something starts, the mini
  island says "New for Claude Code · notices". A click opens Settings > AI agents, which
  has a short message to copy for the agent, without the key, and a button to turn the offer down.
- **The agent does not bring it up by itself.** The server's instructions and the guide tell it what is
  missing, to offer it when the user next asks for something in Lizun. An agent that talks about
  Lizun in the middle of other work would be advertising.
- **Nothing changes without the user.** The steps change the agent's own configuration, so the agent
  does them when the user has pasted the message or agreed.
- **What earlier versions set up keeps working.** Names and fields of tools that hooks call are not changed.
  Steps that have to be done again get a new id.

## Alternatives considered

| Option | Why not |
|---|---|
| Ask the user to paste the whole prompt again | They would have to know that there is something new, and the key travels each time. |
| Lizun edits the agents' configuration files | It would have to follow the formats of programs it does not know, and write into files that decide what those programs run. |
| A version number for the setup | It cannot say that the user turned one thing down, or turned it off in the settings. |
| Tell open sessions that the tools changed | The protocol has a stream for that, which each session would hold open for the one time it is needed. The next session has the new tools anyway. |
| Let the agent announce it at the start of a session | It would do so in every session and every project until somebody reacts. |

## Consequences

- A new tool alone needs nothing: new sessions see it. Only what goes into the agent's configuration
  needs a feature.
- An open session that started before `agent_setup` existed does not have it; the message has the agent
  ask for a new session then.
- Agents are told apart by the name they give. Claude Code in the terminal and in the app is one agent
  with one configuration. Two configurations under one name would count as one.
- If the user removes the hooks by hand, Lizun does not notice. The full prompt sets them up again.
