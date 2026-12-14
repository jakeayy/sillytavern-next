<script lang="ts">
  import { store } from '../lib/store.svelte';

  let mode = $state<'next' | 'last'>('next');
  let built = $derived(mode === 'next' ? store.previewPrompt() : store.lastPrompt);
</script>

<div class="row" style="margin-bottom:10px">
  <button class:primary={mode === 'next'} onclick={() => (mode = 'next')}>Next request</button>
  <button class:primary={mode === 'last'} onclick={() => (mode = 'last')} disabled={!store.lastPrompt}>Last sent</button>
</div>
{#if !built}
  <p class="muted">Nothing to show.</p>
{:else}
  <p class="small">
    ~{built.tokens.toLocaleString()} prompt tokens (estimate) · {built.historyIncluded}/{built.historyTotal} messages in context ·
    {built.activatedWI.length} world info entries · max reply {store.preset.max_tokens} tokens
  </p>
  {#if built.activatedWI.length}
    <p class="small muted">Active entries: {built.activatedWI.map((e) => e.comment || e.keys[0] || 'entry').join(', ')}</p>
  {/if}
  {#if built.stop.length}
    <p class="small muted">Stop strings: {built.stop.map((s) => JSON.stringify(s)).join(', ')}</p>
  {/if}
  {#if built.mode === 'chat'}
    {#each built.messages as m, i (i)}
      <div class="pm">
        <div class="role {m.role}">{m.role}</div>
        <pre>{m.content}</pre>
      </div>
    {/each}
  {:else}
    <pre class="pm">{built.prompt}</pre>
  {/if}
{/if}

<style>
  .pm {
    border: 1px solid var(--border);
    border-radius: 8px;
    margin-bottom: 8px;
    background: var(--bg);
  }
  pre {
    margin: 0;
    padding: 8px 10px;
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 0.85em;
    max-height: 400px;
    overflow: auto;
  }
  .role {
    font-size: 0.75em;
    text-transform: uppercase;
    padding: 4px 10px 0;
    color: var(--accent);
    font-weight: 600;
  }
  .role.user {
    color: var(--ok);
  }
  .role.assistant {
    color: var(--quote);
  }
</style>
