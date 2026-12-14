<script lang="ts">
  import { onMount } from 'svelte';
  import { store, type Panel } from './lib/store.svelte';
  import Icon from './components/Icon.svelte';
  import Login from './components/Login.svelte';
  import Toasts from './components/Toasts.svelte';
  import ChatView from './components/ChatView.svelte';
  import ConnectionPanel from './components/panels/ConnectionPanel.svelte';
  import PresetPanel from './components/panels/PresetPanel.svelte';
  import WorldsPanel from './components/panels/WorldsPanel.svelte';
  import PersonasPanel from './components/panels/PersonasPanel.svelte';
  import SettingsPanel from './components/panels/SettingsPanel.svelte';
  import SyncPanel from './components/panels/SyncPanel.svelte';
  import ChubPanel from './components/panels/ChubPanel.svelte';
  import CharactersPanel from './components/panels/CharactersPanel.svelte';
  import CharacterEditor from './components/panels/CharacterEditor.svelte';
  import GroupEditor from './components/panels/GroupEditor.svelte';
  import ChatsPanel from './components/panels/ChatsPanel.svelte';

  let loadError = $state('');

  onMount(() => {
    store.checkAuth().catch((e) => (loadError = e.message));
  });

  const LEFT: { id: Panel; icon: string; label: string }[] = [
    { id: 'connection', icon: 'plug', label: 'API connection' },
    { id: 'preset', icon: 'sliders', label: 'Generation & prompts' },
    { id: 'worlds', icon: 'book', label: 'World info' },
    { id: 'personas', icon: 'mask', label: 'Personas' },
    { id: 'settings', icon: 'settings', label: 'Settings' },
    { id: 'sync', icon: 'sync', label: 'Sync & backup' },
  ];
  const RIGHT: { id: Panel; icon: string; label: string }[] = [
    { id: 'chub', icon: 'globe', label: 'Browse chub.ai' },
    { id: 'characters', icon: 'users', label: 'Characters' },
  ];
  const leftPanels = new Set<Panel>(['connection', 'preset', 'worlds', 'personas', 'settings', 'sync']);
  let side = $derived(store.panel ? (leftPanels.has(store.panel) ? 'left' : 'right') : null);
  let wide = $derived(store.panel === 'chub' || store.panel === 'charedit');
</script>

{#if !store.auth.checked}
  <div class="center muted">{loadError || 'Loading…'}</div>
{:else if !store.auth.authed}
  <Login />
{:else if !store.ready}
  <div class="center muted">Loading…</div>
{:else}
  <header class="topbar">
    <nav class="row">
      {#each LEFT as b}
        <button class="icon" class:active={store.panel === b.id} title={b.label} aria-label={b.label} onclick={() => store.openPanel(b.id)}>
          <Icon name={b.icon} />
        </button>
      {/each}
    </nav>
    <div class="title grow">
      {#if store.group}{store.group.data.name}{:else if store.char}{store.char.data.name}{/if}
    </div>
    <nav class="row">
      {#each RIGHT as b}
        <button class="icon" class:active={store.panel === b.id} title={b.label} aria-label={b.label} onclick={() => store.openPanel(b.id)}>
          <Icon name={b.icon} />
        </button>
      {/each}
    </nav>
  </header>
  <main>
    <ChatView />
    {#if side}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="scrim" onclick={() => (store.panel = null)}></div>
      <aside class="drawer {side}" class:wide>
        <button class="icon close" onclick={() => (store.panel = null)} aria-label="Close panel"><Icon name="x" /></button>
        <div class="drawer-body scroll">
          {#if store.panel === 'connection'}<ConnectionPanel />
          {:else if store.panel === 'preset'}<PresetPanel />
          {:else if store.panel === 'worlds'}<WorldsPanel />
          {:else if store.panel === 'personas'}<PersonasPanel />
          {:else if store.panel === 'settings'}<SettingsPanel />
          {:else if store.panel === 'sync'}<SyncPanel />
          {:else if store.panel === 'chub'}<ChubPanel />
          {:else if store.panel === 'characters'}<CharactersPanel />
          {:else if store.panel === 'charedit'}<CharacterEditor />
          {:else if store.panel === 'groupedit'}<GroupEditor />
          {:else if store.panel === 'chats'}<ChatsPanel />
          {/if}
        </div>
      </aside>
    {/if}
  </main>
{/if}
<Toasts />

<style>
  .center {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .topbar {
    height: var(--topbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    padding-top: env(safe-area-inset-top);
    background: var(--bg2);
    border-bottom: 1px solid var(--border);
    z-index: 20;
  }
  .topbar nav {
    gap: 2px;
  }
  .title {
    text-align: center;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  main {
    flex: 1;
    position: relative;
    display: flex;
    min-height: 0;
  }
  .scrim {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 0.35);
    z-index: 30;
  }
  .drawer {
    position: absolute;
    top: 0;
    bottom: 0;
    width: min(460px, 100%);
    background: var(--bg2);
    border: 0 solid var(--border);
    z-index: 40;
    display: flex;
    flex-direction: column;
    box-shadow: 0 0 40px rgb(0 0 0 / 0.4);
  }
  .drawer.wide {
    width: min(860px, 100%);
  }
  .drawer.left {
    left: 0;
    border-right-width: 1px;
  }
  .drawer.right {
    right: 0;
    border-left-width: 1px;
  }
  .drawer-body {
    flex: 1;
    padding: 16px;
    padding-bottom: calc(16px + env(safe-area-inset-bottom));
  }
  .close {
    position: absolute;
    right: 8px;
    top: 8px;
    z-index: 2;
  }
  @media (max-width: 520px) {
    .topbar nav :global(button.icon) {
      padding: 5px 4px;
    }
  }
</style>
