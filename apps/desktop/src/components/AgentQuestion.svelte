<script lang="ts">
  import Robot from 'phosphor-svelte/lib/Robot';
  import X from 'phosphor-svelte/lib/X';
  import { agents, type AgentQuestion } from '../lib/agents.svelte';
  import { t } from '../lib/i18n.svelte';
  import { localized } from '../lib/widgets/registry.svelte';
  import WidgetAccess from './WidgetAccess.svelte';

  /** An agent wants to install a widget. `visible` while the island shows it. */
  let {
    question,
    visible,
    oninstalled,
    onlater,
  }: {
    question: AgentQuestion;
    visible: boolean;
    oninstalled: (widgetId: string) => void;
    onlater: () => void;
  } = $props();

  /** The question comes up by itself, perhaps under a cursor that is about to click something
   * else, so the buttons only work once it has been there for a moment. */
  const READY_AFTER_MS = 700;
  let ready = $state(false);

  $effect(() => {
    void question.token;
    ready = false;
    if (!visible) return;
    const timer = setTimeout(() => (ready = true), READY_AFTER_MS);
    return () => clearTimeout(timer);
  });

  const manifest = $derived(localized(question.manifest));
  const agent = $derived(question.agent || t('agents.someAgent'));
  const locked = $derived(!ready || agents.installing);

  async function install(): Promise<void> {
    const installed = await agents.answer(true);
    if (installed) oninstalled(installed);
  }
</script>

<div class="question" role="alertdialog" aria-label={t('agents.asksInstall', { agent })}>
  <header>
    <Robot size={15} weight="fill" />
    <span>{question.replaces ? t('agents.asksUpdate', { agent }) : t('agents.asksInstall', { agent })}</span>
    {#if !agents.error}
      <button class="later" title={t('agents.later')} onclick={onlater}><X size={13} weight="bold" /></button>
    {/if}
  </header>

  <div class="name">{manifest.name} <span class="version">{manifest.version}</span></div>
  {#if manifest.description}<div class="line">{manifest.description}</div>{/if}
  {#if question.sourceChanged}
    <div class="line warning">
      {question.previousSource
        ? t('settings.widgets.sourceChanged', {
            source: question.previousSource === 'local' ? t('settings.widgets.sourceLocal') : question.previousSource,
          })
        : t('settings.widgets.sourceUnknown')}
    </div>
  {:else if question.replaces}
    <div class="line">{t('agents.newAccess', { version: question.replaces })}</div>
  {/if}
  <WidgetAccess widget={manifest} />
  <div class="line path" title={question.origin}>{question.origin}</div>

  {#if agents.error}
    <div class="line warning">{t('agents.failed', { error: agents.error })}</div>
    <footer>
      <button class="secondary" onclick={() => agents.close()}>{t('agents.close')}</button>
    </footer>
  {:else}
    <footer>
      <button class="secondary" disabled={locked} onclick={() => agents.answer(false)}>{t('agents.decline')}</button>
      <button class="primary" disabled={locked} onclick={install}>
        {agents.installing ? t('agents.installing') : question.replaces ? t('agents.update') : t('agents.install')}
      </button>
    </footer>
  {/if}
</div>

<style>
  .question {
    box-sizing: border-box;
    width: 440px;
    padding: 14px 20px 18px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    margin-bottom: 10px;
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
  }

  header span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .later {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-right: -6px;
    border-radius: 12px;
    color: var(--text-secondary);
  }

  .later:hover {
    background: var(--card);
    color: var(--text);
  }

  .name {
    font-size: 17px;
    font-weight: 650;
  }

  .version {
    margin-left: 3px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-tertiary);
  }

  .line {
    margin-top: 4px;
    font-size: 12.5px;
    line-height: 1.4;
    color: var(--text-secondary);
  }

  .warning {
    color: var(--danger);
  }

  .path {
    margin-top: 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--text-tertiary);
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
  }

  footer button {
    height: 30px;
    padding: 0 16px;
    border-radius: 15px;
    font-size: 13px;
    font-weight: 600;
    transition:
      opacity 150ms ease,
      filter 150ms ease;
  }

  footer button:hover:not(:disabled) {
    filter: brightness(1.15);
  }

  footer button:disabled {
    opacity: 0.45;
  }

  .secondary {
    background: var(--card-raised);
  }

  .primary {
    background: var(--accent);
    color: #fff;
  }
</style>
