<script lang="ts">
  import { t, type MessageKey } from '../lib/i18n.svelte';
  import type { WidgetManifest } from '../lib/widgets/registry.svelte';

  /** What a widget gets access to, as a row of chips. */
  let { widget }: { widget: Pick<WidgetManifest, 'permissions' | 'network' | 'apps' | 'settings'> } = $props();

  const PERMISSIONS: Record<string, MessageKey> = {
    'media:read': 'settings.permissions.mediaRead',
    'media:control': 'settings.permissions.mediaControl',
    storage: 'settings.permissions.storage',
    activity: 'settings.permissions.activity',
    system: 'settings.permissions.system',
    links: 'settings.permissions.links',
    'clipboard:write': 'settings.permissions.clipboardWrite',
  };
</script>

<!-- A manifest may list a permission or origin twice; each is shown once. -->
<div class="chips">
  {#each new Set(widget.permissions) as permission (permission)}
    <span class="chip">{permission in PERMISSIONS ? t(PERMISSIONS[permission]) : permission}</span>
  {/each}
  {#each new Set(widget.network) as origin (origin)}
    <!-- Plain HTTP is only allowed to this computer, where the widget can drive another program. -->
    {#if origin.startsWith('http://')}
      <span class="chip strong">{t('settings.permissions.local', { port: origin.split(':').pop() ?? '' })}</span>
    {:else}
      <span class="chip">{t('settings.permissions.network', { origin })}</span>
    {/if}
  {/each}
  {#each widget.apps ?? [] as app (app.id)}
    <span class="chip strong">{t('settings.permissions.app', { name: app.name })}</span>
  {/each}
  <!-- Addresses typed into its settings are reachable too; the user chooses them. -->
  {#if widget.settings.some((setting) => setting.type === 'url')}
    <span class="chip strong">{t('settings.permissions.userAddress')}</span>
  {/if}
  {#if !widget.permissions.length && !widget.network.length && !widget.apps?.length && !widget.settings.some((setting) => setting.type === 'url')}
    <span class="chip">{t('settings.permissions.none')}</span>
  {/if}
</div>

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 8px;
  }

  .chip {
    padding: 2px 8px;
    border-radius: 10px;
    font-size: 11.5px;
    background: var(--card-raised);
    color: var(--text-secondary);
  }

  /* Access that reaches beyond the widget: other programs on this computer. */
  .chip.strong {
    color: var(--text);
    font-weight: 600;
  }
</style>
