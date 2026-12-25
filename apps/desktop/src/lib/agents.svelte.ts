import { i18n, t } from './i18n.svelte';
import { invoke, listen } from './platform';
import { forgetLegacyStorage, type PendingInstall } from './widgets/installer.svelte';

/** State of the server for AI agents (see src-tauri/src/agents/mod.rs). */
export interface AgentsStatus {
  enabled: boolean;
  port: number;
  listening: boolean;
  /** Why the server is not listening, such as the port being used by another app. */
  error: string | null;
  /** The agents Lizun knows, the latest first, with the time of their last request in ms since
   * the Unix epoch, or null when there was none since Lizun started. The name is empty when the
   * agent did not say it. */
  agents: { name: string; at: number | null; missing: AgentFeature[] }[];
}

/** Something an agent has to set up on its side (see src-tauri/src/agents/setup.rs). */
export type AgentFeature = 'notices';

/** An agent wants to install a widget (see src-tauri/src/agents/question.rs). */
export interface AgentQuestion extends PendingInstall {
  agent: string;
}

/** An agent is done, needs the user or was stopped by an error, or Lizun has something new for it
 * (see src-tauri/src/agents/notices.rs). */
export interface AgentNotice {
  id: number;
  /** Empty when the agent did not say. */
  agent: string;
  event: 'done' | 'waiting' | 'failed' | 'news';
  /** Name of the folder it works in, or what is new; may be empty. */
  detail: string;
  /** In ms since the Unix epoch. */
  at: number;
}

interface News {
  notices: AgentNotice[];
  latest: AgentNotice | null;
}

const NOTICE_TEXTS = { done: 'agents.done', waiting: 'agents.waiting', failed: 'agents.stopped', news: 'agents.news' } as const;

export function noticeText({ agent, event }: AgentNotice): string {
  return t(NOTICE_TEXTS[event], { agent: agent || t('agents.someAgent') });
}

/** Everything about a notice, for the pointer resting on it. */
export function noticeTitle(notice: AgentNotice): string {
  const said = noticeText(notice);
  return t('agents.noticeTitle', {
    text: notice.detail ? t('agents.inFolder', { text: said, folder: notice.detail }) : said,
    time: new Date(notice.at).toLocaleTimeString(i18n.language, { hour: '2-digit', minute: '2-digit' }),
  });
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

  /** What agents said and the user has not seen in the open island yet, the latest first. */
  notices = $state.raw<AgentNotice[]>([]);
  /** The notice the mini island shows for a while. */
  announced = $state.raw<AgentNotice | null>(null);
  /** What an agent has just said; `seen` when the user has the agent in front of them anyway. */
  news = $state.raw<{ notice: AgentNotice; seen: boolean } | null>(null);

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
    await listen<News>('agents://notices', (news) => this.#hear(news));
    this.#hear((await invoke<News>('agents_notices')) ?? { notices: [], latest: null });
  }

  #hear({ notices, latest }: News): void {
    this.notices = notices;
    const isNew = latest !== null && notices.some(({ id }) => id === latest.id);
    if (isNew) this.announced = latest;
    else if (!notices.some(({ id }) => id === this.announced?.id)) this.announced = null;
    if (latest) this.news = { notice: latest, seen: !isNew };
  }

  /** The user has had the notices in front of them in the open island. */
  noticesSeen(): void {
    this.announced = null;
    if (!this.notices.length) return;
    const ids = this.notices.map(({ id }) => id);
    this.notices = [];
    invoke('agents_notices_seen', { ids }).catch((err) => console.warn('agents', err));
  }

  /** Goes to the agent's window, or to the settings with what is new. */
  openNotice({ id }: AgentNotice): void {
    invoke('agents_notice_open', { id }).catch((err) => console.warn('agents', err));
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
