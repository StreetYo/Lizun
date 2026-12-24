import { invoke, listen } from '../platform';
import type { WidgetManifest } from './registry.svelte';

/** A widget of the library (see src-tauri/src/widget_catalog.rs). */
export interface LibraryWidget {
  manifest: WidgetManifest;
  /** `<owner>/<repo>` on GitHub. */
  repository: string;
  /** Address of the widget's picture. */
  picture: string | null;
  /** `taken` is a widget whose id one of Lizun's own widgets has. */
  state: 'available' | 'installed' | 'update' | 'taken';
  /** The newer version wants access the installed one does not have. */
  asksForMore: boolean;
}

interface Library {
  widgets: LibraryWidget[];
  error: string | null;
}

/** The widgets the settings window offers to install, and which of them are installed. */
class WidgetLibrary {
  widgets = $state<LibraryWidget[]>([]);
  error = $state<string | null>(null);
  loading = $state(false);

  readonly updates = $derived(this.widgets.filter((widget) => widget.state === 'update').length);

  async start(): Promise<() => void> {
    await this.load();
    return listen('widget-catalog://changed', () => void this.load());
  }

  /** Reads the list the core has, or with `refresh` has it look for a newer one first. */
  async load(refresh = false): Promise<void> {
    if (refresh) this.loading = true;
    try {
      const library = await invoke<Library>('widget_library', { refresh });
      this.widgets = library.widgets;
      if (refresh) this.error = library.error;
    } catch (err) {
      this.error = String(err);
    } finally {
      if (refresh) this.loading = false;
    }
  }
}

export const widgetLibrary = new WidgetLibrary();
