<script lang="ts">
  import CalendarBlank from 'phosphor-svelte/lib/CalendarBlank';

  /** Says that a day has no events. */
  let { text }: { text: string } = $props();
</script>

<div>
  <CalendarBlank size={18} weight="fill" />
  <span>{text}</span>
</div>

<style>
  div {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    font-size: 14px;
    font-weight: 500;
    color: var(--text-secondary);
    text-align: center;
  }
</style>
