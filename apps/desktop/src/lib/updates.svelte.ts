import { invoke, listen } from './platform';

/** How Lizun's own updates stand (see `Status` in src-tauri/src/updater.rs). */
export interface UpdateStatus {
  /** False for copies that do not update themselves. */
  supported: boolean;
  stage: 'idle' | 'checking' | 'downloading' | 'ready' | 'installing';
  version: string | null;
  percent: number | null;
  /** Milliseconds since the epoch. */
  checkedAt: number | null;
  error: string | null;
}

class Updates {
  status = $state<UpdateStatus | null>(null);

  #started = false;

  async start(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    await listen<UpdateStatus>('updater://changed', (status) => (this.status = status));
    this.status = await invoke<UpdateStatus>('update_status');
  }

  /** Looks for a new version; how it goes arrives in `status`. */
  check(): Promise<void> {
    return invoke('update_check');
  }

  /** Installs the downloaded version, which starts Lizun again. */
  install(): Promise<void> {
    return invoke('update_install');
  }
}

export const updates = new Updates();
