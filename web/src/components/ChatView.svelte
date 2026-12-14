<script lang="ts">
  import { tick } from 'svelte';
  import { store } from '../lib/store.svelte';
  import { blobUrl } from '../lib/api';
  import Message from './Message.svelte';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import PromptInspector from './PromptInspector.svelte';
  import { exportChatJsonl, importChatFile } from '../lib/chatio';

  let input = $state('');
  let list: HTMLDivElement | undefined = $state();
  let stick = true;
  let showMenu = $state(false);
  let showNote = $state(false);
  let showPrompt = $state(false);
  let ta: HTMLTextAreaElement | undefined = $state();
  let visible = $state(60);

  let shown = $derived(store.messages.slice(-visible));

  function onScroll() {
    if (!list) return;
    stick = list.scrollHeight - list.scrollTop - list.clientHeight < 80;
    if (list.scrollTop < 40 && visible < store.messages.length) {
      const h = list.scrollHeight;
      visible += 40;
      tick().then(() => list && (list.scrollTop = list.scrollHeight - h));
    }
  }

  $effect(() => {
    // Track content changes so streaming keeps the view pinned to the bottom.
    void store.messages.length;
    void store.messages.at(-1)?.data.swipes[store.messages.at(-1)!.data.swipe_id];
    if (stick && list) tick().then(() => list && (list.scrollTop = list.scrollHeight));
  });

  $effect(() => {
    void store.chat?.id;
    visible = 60;
    stick = true;
  });

  $effect(() => {
    if (store.impersonated !== null) {
      input = store.impersonated;
    }
  });

  function autosize() {
    if (!ta) return;
    ta.style.height = 'auto';
    ta.style.height = Math.min(ta.scrollHeight, window.innerHeight * 0.4) + 'px';
  }

  async function send() {
    if (store.generating) return;
    const text = input;
    input = '';
    store.impersonated = null;
    stick = true;
    await tick();
    autosize();
    await store.send(text);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.shiftKey || e.isComposing) return;
    const mode = store.settings.send_on_enter;
    const touch = window.matchMedia('(pointer: coarse)').matches;
    if (mode === 'always' || (mode === 'desktop' && !touch)) {
      e.preventDefault();
      send();
    }
  }

  function act(fn: () => unknown) {
    showMenu = false;
    fn();
  }

  async function regenerate() {
    const last = store.messages.at(-1);
    if (last?.data.role === 'char') await store.generate('normal', { swipe: true });
    else await store.generate('normal');
  }

  let recent = $derived(
    [...store.characters].sort((a, b) => (b.data.last_chat_at ?? b.updated_at) - (a.data.last_chat_at ?? a.updated_at)).slice(0, 8),
  );
</script>

<section class="chat">
  {#if !store.chat}
    <div class="welcome scroll">
      <h1>Welcome</h1>
      {#if !store.connections.length}
        <p>Start by adding an API connection: <button onclick={() => (store.panel = 'connection')}>Set up API</button></p>
      {/if}
      {#if recent.length}
        <h3>Recent characters</h3>
        <div class="recent">
          {#each recent as c (c.id)}
            <button class="rc" onclick={() => store.openCharacter(c.id)}>
              {#if c.data.avatar}<img class="avatar" src={blobUrl(c.data.avatar)} alt="" width="64" height="64" />{/if}
              <span>{c.data.name}</span>
            </button>
          {/each}
        </div>
      {:else}
        <p class="muted">No characters yet. Import a card or browse chub.ai.</p>
        <div class="row">
          <button onclick={() => (store.panel = 'characters')}><Icon name="users" size={16} /> Characters</button>
          <button onclick={() => (store.panel = 'chub')}><Icon name="globe" size={16} /> Browse chub.ai</button>
        </div>
      {/if}
    </div>
  {:else}
    <div class="chatbar row">
      <button class="ghost small" onclick={() => (store.panel = 'chats')} title="Chat history">
        <Icon name="chat" size={16} />
        <span class="ct">{store.chat.data.title}</span>
      </button>
      <span class="grow"></span>
      <button class="icon" title="New chat" onclick={() => store.newChat()}><Icon name="plus" size={18} /></button>
      <button class="icon" class:active={!!store.chat.data.author_note} title="Author's note" onclick={() => (showNote = true)}>
        <Icon name="note" size={18} />
      </button>
      <button class="icon" title="Prompt inspector" onclick={() => (showPrompt = true)}><Icon name="code" size={18} /></button>
      <button
        class="icon"
        title="Edit character"
        onclick={() => {
          if (store.group) {
            store.editingGroupId = store.group.id;
            store.panel = 'groupedit';
          } else {
            store.editingCharId = store.char!.id;
            store.panel = 'charedit';
          }
        }}><Icon name="edit" size={18} /></button>
    </div>
    <div class="messages scroll" bind:this={list} onscroll={onScroll}>
      <div class="inner">
        {#if visible < store.messages.length}
          <div class="muted small center">Scroll up for older messages</div>
        {/if}
        {#each shown as m, i (m.id)}
          <Message msg={m} isLast={i === shown.length - 1} />
        {/each}
      </div>
    </div>
    {#if store.group && store.group.data.strategy === 'manual' && !store.generating}
      <div class="speakers row">
        <span class="muted small">Speak:</span>
        {#each store.groupChars.filter((c) => !store.group!.data.disabled.includes(c.id)) as c (c.id)}
          <button class="small" onclick={() => store.generate('normal', { speaker: c })}>{c.data.name}</button>
        {/each}
      </div>
    {/if}
    <div class="composer">
      <div class="inner row">
        <div class="menu-wrap">
          <button class="icon" onclick={() => (showMenu = !showMenu)} aria-label="More actions"><Icon name="menu" /></button>
          {#if showMenu}
            <div class="menu card">
              <button class="ghost" disabled={store.generating} onclick={() => act(regenerate)}><Icon name="redo" size={16} /> Regenerate</button>
              <button class="ghost" disabled={store.generating} onclick={() => act(() => store.generate('continue'))}>
                <Icon name="forward" size={16} /> Continue
              </button>
              <button class="ghost" disabled={store.generating} onclick={() => act(() => store.generate('impersonate'))}>
                <Icon name="mask" size={16} /> Impersonate
              </button>
              <button class="ghost" onclick={() => act(() => exportChatJsonl())}><Icon name="download" size={16} /> Export chat</button>
              <button class="ghost" onclick={() => act(() => importChatFile())}><Icon name="upload" size={16} /> Import chat (.jsonl)</button>
            </div>
          {/if}
        </div>
        <textarea
          bind:this={ta}
          bind:value={input}
          oninput={autosize}
          onkeydown={onKey}
          rows="1"
          placeholder={store.generating ? 'Generating…' : 'Type a message'}
        ></textarea>
        {#if store.generating}
          <button class="icon send stop" onclick={() => store.stop()} aria-label="Stop"><Icon name="stop" /></button>
        {:else}
          <button class="icon send" onclick={send} aria-label="Send"><Icon name="send" /></button>
        {/if}
      </div>
    </div>
  {/if}
</section>

{#if showNote && store.chat}
  <Modal title="Author's note" onclose={() => (showNote = false)}>
    <p class="hint">Inserted near the end of the prompt for this chat only. Supports macros like {'{{char}}'}.</p>
    <textarea rows="6" bind:value={store.chat.data.author_note}></textarea>
    <div class="grid2" style="margin-top:10px">
      <label class="field"><span>Depth (messages from the end)</span><input type="number" min="0" bind:value={store.chat.data.an_depth} placeholder="4" /></label>
      <label class="field"><span>Role</span>
        <select bind:value={store.chat.data.an_role}>
          <option value="system">System</option><option value="user">User</option><option value="assistant">Assistant</option>
        </select>
      </label>
    </div>
    <h3>Chat-specific</h3>
    <label class="field"><span>Persona for this chat</span>
      <select bind:value={store.chat.data.persona_id}>
        <option value={undefined}>(global default)</option>
        {#each store.personas as p (p.id)}<option value={p.id}>{p.data.name}</option>{/each}
      </select>
    </label>
    <div class="field"><span class="label">Extra lorebooks for this chat</span>
      {#each store.worlds as w (w.id)}
        <label class="check">
          <input
            type="checkbox"
            checked={store.chat.data.world_ids?.includes(w.id)}
            onchange={(e) => {
              const ids = new Set(store.chat!.data.world_ids ?? []);
              if ((e.target as HTMLInputElement).checked) ids.add(w.id);
              else ids.delete(w.id);
              store.chat!.data.world_ids = [...ids];
            }}
          />{w.data.name}
        </label>
      {/each}
    </div>
    <button class="primary" onclick={() => store.saveChatMeta().then(() => (showNote = false))}>Save</button>
  </Modal>
{/if}

{#if showPrompt}
  <Modal title="Prompt inspector" wide onclose={() => (showPrompt = false)}>
    <PromptInspector />
  </Modal>
{/if}

<style>
  .chat {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .welcome {
    padding: 24px;
    max-width: var(--chat-width);
    margin: 0 auto;
    width: 100%;
  }
  .recent {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
    gap: 10px;
  }
  .rc {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 12px 6px;
    background: var(--bg2);
  }
  .rc img {
    width: 64px;
    height: 64px;
  }
  .chatbar {
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
    gap: 2px;
  }
  .chatbar .ghost {
    display: flex;
    gap: 6px;
    align-items: center;
    max-width: 60%;
  }
  .ct {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .messages {
    flex: 1;
  }
  .inner {
    max-width: var(--chat-width);
    margin: 0 auto;
    width: 100%;
  }
  .center {
    text-align: center;
    padding: 8px;
  }
  .speakers {
    max-width: var(--chat-width);
    margin: 0 auto;
    padding: 6px 10px;
    flex-wrap: wrap;
  }
  .composer {
    border-top: 1px solid var(--border);
    background: var(--bg2);
    padding: 8px;
    padding-bottom: calc(8px + env(safe-area-inset-bottom));
  }
  .composer .inner {
    align-items: flex-end;
    gap: 4px;
  }
  .composer textarea {
    min-height: 42px;
    max-height: 40vh;
    resize: none;
    border-radius: 12px;
  }
  .send {
    color: var(--accent);
    height: 42px;
    width: 42px;
  }
  .stop {
    color: var(--danger);
  }
  .menu-wrap {
    position: relative;
  }
  .menu-wrap > .icon {
    height: 42px;
  }
  .menu {
    position: absolute;
    bottom: 48px;
    left: 0;
    display: flex;
    flex-direction: column;
    min-width: 220px;
    padding: 6px;
    z-index: 10;
    box-shadow: 0 8px 30px rgb(0 0 0 / 0.35);
  }
  .menu button {
    text-align: left;
    display: flex;
    gap: 8px;
    align-items: center;
  }
</style>
