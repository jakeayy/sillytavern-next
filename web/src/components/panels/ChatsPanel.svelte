<script lang="ts">
  import { api } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import type { ChatSummary } from '../../lib/types';

  let chats = $state<ChatSummary[]>([]);
  let q = $state('');

  async function load() {
    const query = store.group ? { group_id: store.group.id } : store.char ? { character_id: store.char.id } : null;
    if (query) chats = await api.chats(query);
  }

  $effect(() => {
    void store.chat?.id;
    load();
  });

  async function rename(c: ChatSummary) {
    const t = prompt('Chat title', c.data.title);
    if (!t) return;
    c.data.title = t;
    await api.save('chat', c.id, $state.snapshot(c.data));
    if (store.chat?.id === c.id) store.chat.data.title = t;
  }

  async function remove(c: ChatSummary) {
    if (!confirm(`Delete chat "${c.data.title}"?`)) return;
    await store.deleteChat(c.id);
    await load();
  }

  let shown = $derived(chats.filter((c) => !q || (c.data.title + ' ' + c.preview).toLowerCase().includes(q.toLowerCase())));
</script>

<h2>Chats with {store.group?.data.name ?? store.char?.data.name ?? ''}</h2>
<div class="row field">
  <input type="search" class="grow" placeholder="Search chats" bind:value={q} />
  <button onclick={() => store.newChat().then(load)}>New chat</button>
</div>
{#each shown as c (c.id)}
  <div class="chat card" class:active={store.chat?.id === c.id}>
    <button class="ghost open" onclick={() => store.loadChat(c).then(() => (store.panel = null))}>
      <strong>{c.data.title}</strong>
      <span class="muted small">{c.message_count} messages · {new Date(c.updated_at).toLocaleString()}</span>
      {#if c.preview}<span class="small prev">{c.preview}</span>{/if}
    </button>
    <div class="row">
      <button class="ghost small" onclick={() => rename(c)}>Rename</button>
      <button class="ghost small danger" onclick={() => remove(c)}>Delete</button>
    </div>
  </div>
{/each}

<style>
  .chat {
    margin-bottom: 8px;
    padding: 6px;
  }
  .chat.active {
    border-color: var(--accent);
  }
  .open {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    text-align: left;
    width: 100%;
  }
  .prev {
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
</style>
