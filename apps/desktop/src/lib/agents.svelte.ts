import { invoke, listen } from './platform';
import { forgetLegacyStorage, type PendingInstall } from './widgets/installer.svelte';

/** State of the server for AI agents (see src-tauri/src/agents/mod.rs). */
export interface AgentsStatus {
  enabled: boolean;
  port: number;
  listening: boolean;
  /** Why the server is not listening, such as the port being used by another app. */
  error: string | null;
  /** Agents that connected since Lizun started, the latest first, with the time of their last
   * request in ms since the Unix epoch. The name is empty when the agent did not say it. */
  agents: { name: string; at: number }[];
}

/** An agent wants to install a widget (see src-tauri/src/agents/question.rs). */
export interface AgentQuestion extends PendingInstall {
  agent: string;
}

class AgentsStore {
  /** For the settings window. */
  status = $state<AgentsStatus | null>(null);

  /** The question the island shows. */
  question = $state<AgentQuestion | null>(null);
  installing = $state(false);
  /** Why the widget the user agreed to could not be installed; the question stays with it until
   * it is closed. */
  error = $state<string | null>(null);

  /** The question in the core, which can end while the island still shows how it went. */
  #current: AgentQuestion | null = null;
  #started = false;
  #asking = false;

  async start(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    await listen<AgentsStatus>('agents://status', (status) => (this.status = status));
    this.status = (await invoke<AgentsStatus>('agents_status')) ?? null;
  }

  async startAsking(): Promise<void> {
    if (this.#asking) return;
    this.#asking = true;
    await listen<AgentQuestion | null>('agents://question', (question) => this.#show(question));
    this.#show((await invoke<AgentQuestion | null>('agents_question')) ?? null);
  }

  #show(question: AgentQuestion | null): void {
    this.#current = question;
    if (!this.installing && !this.error) this.question = question;
  }

  /** Passes the user's answer on. Returns the id of the widget that was installed. */
  async answer(install: boolean): Promise<string | null> {
    const question = this.question;
    if (!question || this.installing || this.error) return null;
    const { token, manifest, sourceChanged } = question;
    if (install) {
      this.installing = true;
      // The core deletes the earlier widget's data; see WidgetInstaller.confirm.
      if (sourceChanged) forgetLegacyStorage(manifest.id);
    } else {
      this.question = null;
    }
    let installed: string | null = null;
    try {
      await invoke('agents_answer', { token, install });
      if (install) installed = manifest.id;
    } catch (err) {
      if (install) this.error = String(err);
    }
    if (this.#current?.token === token) this.#current = null;
    this.installing = false;
    if (!this.error) this.question = this.#current;
    return installed;
  }

  /** Closes a question that ended with an error. */
  close(): void {
    this.error = null;
    this.question = this.#current;
  }
}

export const agents = new AgentsStore();
