<script lang="ts">
  import { store } from '../lib/store.svelte';
  import { renderMarkdown } from '../lib/markdown';
  import { blobUrl } from '../lib/api';
  import type { Msg } from '../lib/types';
  import Icon from './Icon.svelte';

  let { msg, isLast }: { msg: Msg; isLast: boolean } = $props();

  let editing = $state(false);
  let draft = $state('');
  let showActions = $state(false);

  let d = $derived(msg.data);
  let text = $derived(d.swipes[d.swipe_id] ?? '');
  let info = $derived(d.swipe_info?.[d.swipe_id]);
  let streaming = $derived(store.streamingId === msg.id);
  let html = $derived(renderMarkdown(text));
  let avatar = $derived.by(() => {
    if (d.role === 'user') return store.persona?.data.avatar;
    if (d.role === 'char') {
      if (store.group) return store.groupChars.find((c) => c.id === d.char_id)?.data.avatar;
      return store.char?.data.avatar;
    }
    return undefined;
  });
  let canSwipe = $derived(isLast && d.role === 'char' && !store.generating);
  let truncated = $derived(isLast && !streaming && info?.finish === 'length');

  function startEdit() {
    draft = text;
    editing = true;
  }
  async function saveEdit() {
    await store.editMessage(msg.id, draft);
    editing = false;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') editing = false;
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) saveEdit();
  }
  async function toggleHidden() {
    msg.data.hidden = !msg.data.hidden;
    await store.persist(msg);
  }
  function copy() {
    navigator.clipboard?.writeText(text);
    store.toast('Copied', 'ok');
  }
  function fmtUsage() {
    const u = info?.usage;
    if (!u || (!u.prompt_tokens && !u.completion_tokens)) return '';
    let s = `${u.prompt_tokens ?? '?'} in`;
    if (u.cached_tokens) s += ` (${u.cached_tokens} cached)`;
    s += ` · ${u.completion_tokens ?? '?'} out`;
    if (u.reasoning_tokens) s += ` (${u.reasoning_tokens} reasoning)`;
    return s;
  }
</script>

<article class="mes {d.role}" class:hidden-mes={d.hidden}>
  {#if store.settings.avatar_style !== 'none' && d.role !== 'system'}
    {#if avatar}
      <img class="avatar" src={blobUrl(avatar)} alt="" width="44" height="44" loading="lazy" />
    {:else}
      <div class="avatar placeholder">{d.name.slice(0, 1)}</div>
    {/if}
  {/if}
  <div class="body">
    <header class="row">
      <strong class="name">{d.name}</strong>
      {#if d.hidden}<span class="tag">hidden from prompt</span>{/if}
      <span class="grow"></span>
      {#if d.swipes.length > 1 || canSwipe}
        <span class="muted small">{d.swipe_id + 1}/{d.swipes.length}</span>
      {/if}
      <button class="icon" onclick={() => (showActions = !showActions)} aria-label="Message actions"><Icon name="more" size={18} /></button>
    </header>

    {#if showActions && !editing}
      <div class="actions row wrap">
        <button class="icon" title="Edit" onclick={startEdit}><Icon name="edit" size={17} /></button>
        <button class="icon" title="Copy" onclick={copy}><Icon name="copy" size={17} /></button>
        <button class="icon" title="Branch chat from here" onclick={() => store.branch(msg.id)}><Icon name="branch" size={17} /></button>
        <button class="icon" title={d.hidden ? 'Include in prompt' : 'Hide from prompt'} onclick={toggleHidden}>
          <Icon name={d.hidden ? 'eye' : 'eyeoff'} size={17} />
        </button>
        <button class="icon" title="Delete message" onclick={() => store.deleteMessage(msg.id)}><Icon name="trash" size={17} /></button>
        <button class="ghost small danger" onclick={() => confirm('Delete this and all later messages?') && store.deleteFrom(msg.id)}>
          Delete from here
        </button>
      </div>
    {/if}

    {#if info?.reasoning && store.settings.show_reasoning}
      <details class="reasoning">
        <summary class="muted small">Reasoning</summary>
        <div class="small">{info.reasoning}</div>
      </details>
    {:else if streaming && store.streamReasoning && store.settings.show_reasoning}
      <details class="reasoning" open>
        <summary class="muted small">Thinking…</summary>
        <div class="small">{store.streamReasoning}</div>
      </details>
    {/if}

    {#if editing}
      <!-- svelte-ignore a11y_autofocus -->
      <textarea bind:value={draft} onkeydown={onKey} rows={Math.min(20, draft.split('\n').length + 2)} autofocus></textarea>
      <div class="row" style="margin-top:6px">
        <button class="primary" onclick={saveEdit}>Save</button>
        <button onclick={() => (editing = false)}>Cancel</button>
      </div>
    {:else}
      <div class="mes-text" class:streaming>
        {#if text}{@html html}{:else if streaming}<span class="dots"><i></i><i></i><i></i></span>{/if}
      </div>
    {/if}

    {#if truncated}
      <div class="trunc row small">
        <span class="muted">Reply hit the token limit.</span>
        <button class="ghost small" onclick={() => store.generate('continue')}>Continue</button>
      </div>
    {/if}

    <footer class="row">
      {#if canSwipe}
        <button class="icon" disabled={d.swipe_id === 0} onclick={() => store.swipe(msg.id, -1)} aria-label="Previous swipe">
          <Icon name="left" size={18} />
        </button>
      {/if}
      {#if store.settings.show_usage && fmtUsage()}
        <span class="muted tiny">{fmtUsage()}</span>
      {/if}
      <span class="grow"></span>
      {#if canSwipe}
        <button class="icon" onclick={() => store.swipe(msg.id, 1)} aria-label="Next swipe or regenerate">
          <Icon name="right" size={18} />
        </button>
      {/if}
    </footer>
  </div>
</article>

<style>
  .mes {
    display: flex;
    gap: 12px;
    padding: 12px 14px 6px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  }
  .mes.user {
    background: color-mix(in srgb, var(--bg2) 60%, transparent);
  }
  .mes.system {
    font-style: italic;
    color: var(--muted);
  }
  .hidden-mes {
    opacity: 0.55;
  }
  .avatar {
    width: 44px;
    height: 44px;
  }
  .placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 700;
    color: var(--muted);
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  header {
    min-height: 28px;
  }
  .name {
    font-size: 0.95em;
  }
  .actions {
    gap: 2px;
    margin-bottom: 4px;
  }
  .mes-text {
    overflow-wrap: anywhere;
  }
  .reasoning {
    border-left: 2px solid var(--border);
    padding-left: 8px;
    margin: 2px 0 8px;
    white-space: pre-wrap;
  }
  .reasoning div {
    max-height: 260px;
    overflow-y: auto;
    color: var(--muted);
  }
  footer {
    min-height: 26px;
  }
  .tiny {
    font-size: 0.72em;
  }
  .trunc {
    margin-top: 6px;
  }
  .dots i {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 4px;
    border-radius: 50%;
    background: var(--muted);
    animation: blink 1.2s infinite both;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.2s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.4s;
  }
  @keyframes blink {
    0%,
    80%,
    100% {
      opacity: 0.2;
    }
    40% {
      opacity: 1;
    }
  }
</style>
