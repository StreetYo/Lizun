# ADR 0017: The mini island makes way for the mouse

Status: accepted (2026-12-25). Changes how the island opens, which so far was by pointing anywhere
at it.

## Context

The mini island is always on screen by default and lies over whatever is at the top of the window
below: browser tabs, a title bar, a search field. Those could not be clicked. Pointing there opened
the island, which covered even more.

## Decision

- While the mouse is near the mini island, the mini island goes into the top edge, and clicks reach the
  window below. It comes back when the mouse has been away for a quarter of a second.
- Near is a half circle around the middle of the mini island, and the mini island itself, which can be
  wider than the circle. The radius is a setting, from 0 to 400 pixels. The default of 80 has the mini
  island gone by the time the mouse gets there.
- Settings > General shows the half circle on a picture of the user's screen, to scale. A cursor in it
  plays what happens, and the user can try it with their own.
- The island opens from the very top edge of the screen, 4 pixels high, after the hover delay. This is
  how it already opened in the "Hidden" mode, so all modes now open the same way. The edge is easy to
  hit, since the mouse stops there. The shortcut works as before.
- The mini island goes in about 0.15 s, and the input region shrinks as soon as nothing is left to see.
- A panel that is still closing opens again when the mouse comes back to it.
- While something is dragged the mini island stays, since it may be meant for the tray.
- What an agent said (see [ADR 0015](0015-notices-from-agents.md)) waits until the mini island is
  back, since it cannot be seen before.
- It is on by default, and Settings > General turns it off. Pointing anywhere at the mini island then
  opens it, as before.

The window gets no input beside the mini island, so the page cannot see the mouse coming or leaving. A
thread in the core looks where it is (`src-tauri/src/make_way.rs`): every 15 ms close to the mini
island, every 40 ms farther away and every 100 ms when it rests. It does not look at all while the
island is open, in the "Hidden" mode or with the setting off.

## Alternatives considered

| Option | Why not |
|---|---|
| Let clicks through and keep the mini island visible | The user cannot see what they are about to click. |
| Hide only once the mouse is on it | It is still going when a quick click comes. The distance 0 does this. |
| The same distance from every side of the mini island | A half circle is easier to picture, and with the eyes alone, the default, there is little difference. |
| Open on a click | The click is what the window below should get. |
| Off by default | Whoever is bothered by the island would have to find the setting first. |
| A system-wide mouse hook | Every mouse move of every program would wait for it, and antivirus programs distrust it. |

## Consequences

- People used to pointing at the mini island see it go up; following it to the edge opens it.
- Clicking the eyes a few times to please them works only with this turned off, and with a large
  distance they rarely get to follow a mouse close by.
- A drag that shows no picture under the mouse is not noticed. The mini island goes, and the file can
  be dropped at the top edge.
- With a second monitor above the primary one the mouse does not stop at the edge, so the island is
  harder to open there, as it already was in the "Hidden" mode.
