# ADR 0013: A widget library in the app, and widgets that update by themselves

Status: accepted (2026-12-25). Builds on [ADR 0005](0005-installing-widgets.md).

## Context

To install a widget, a user had to find the catalog page in the repository, copy a link, paste
it into the settings and agree to the widget's access. Few people get that far. An installed
widget stayed at its version until its link was pasted again, which nobody does.

ADR 0005 left both for later: an index that points to the links, and updates from the recorded
source.

## Decision

- **Settings > Library lists the widgets of the catalog** with a picture, what each one does and
  everything it gets access to. One click installs it. The pencil mode of the island has a
  button that opens the library.
- **The list is one file, `site/widgets/catalog.json`.** The website serves it, so new widgets
  and versions reach users without a new Lizun. A copy is built into the program for the first
  moments after the start and for when the website cannot be reached.
- **Every entry is pinned to a commit and carries the widget's manifest.** Lizun installs exactly
  that commit, and only if its manifest is the listed one. So a change to a widget's repository
  reaches nobody until the list changes, which goes through a review in this repository, and the
  access shown on the card is what the widget gets.
- **No second question for library widgets.** The card already shows what ADR 0005 has the user
  agree to. The question comes back when the widget would replace one from another source, since
  that deletes the earlier widget's settings and data. Links, archives and folders ask as before.
- **Widgets from the library update by themselves**, looked for shortly after the start and every
  six hours, and installed once the computer has been idle for five minutes, because an update
  starts the widget over. That happens only if the widget was installed from the listed
  repository and the new version asks for no permission, site or program it did not have.
  Otherwise the card offers the update and says why it waits.
- **One switch.** "Update automatically" in Settings > About covers Lizun and the widgets.
- `scripts/widget-catalog.mjs` moves the entries to the newest commits and prints a link to the
  changes of each, for the review.

## Alternatives considered

| Option | Why not |
|---|---|
| Follow each repository's default branch | Whoever gets into one widget's repository gets into every installed copy the same day. |
| Read the versions through the GitHub API | Rate-limited without a token, and it says nothing about access before the download. |
| A signed list | HTTPS and the repository's access rules cover the same risk for now; the widgets run in a sandbox. Lizun's own updates, which do not, are signed. |
| Install from the card but still ask | The same list of permissions twice in a row teaches people to click through it. |

## Consequences

- A new version of a widget needs a change here after the one in its own repository.
- A widget that needs a newer Lizun than the user has is left out of their list, since its
  manifest cannot be read.
- Widgets installed before sources were recorded, or copied in by hand, do not update by
  themselves. Installing them from the library asks first and starts them with fresh settings.
- The pictures come from the website, so opening the library offline shows an icon instead.
