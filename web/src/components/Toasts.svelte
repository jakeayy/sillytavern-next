<script lang="ts">
  import { store } from '../lib/store.svelte';
</script>

<div class="toasts" aria-live="polite">
  {#each store.toasts as t (t.id)}
    <div class="toast {t.kind}">{t.text}</div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    bottom: 90px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 200;
    width: min(480px, calc(100% - 24px));
    pointer-events: none;
  }
  .toast {
    background: var(--bg3);
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    padding: 10px 14px;
    border-radius: 10px;
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.35);
    word-break: break-word;
  }
  .error {
    border-left-color: var(--danger);
  }
  .ok {
    border-left-color: var(--ok);
  }
</style>
