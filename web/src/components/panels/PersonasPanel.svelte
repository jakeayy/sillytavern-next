<script lang="ts">
  import { api, blobUrl, pickFile } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import type { Persona } from '../../lib/types';

  let editId = $state<string | null>(null);
  let draft = $state<Persona>({ name: '', description: '' });

  function edit(id: string) {
    const p = store.personas.find((x) => x.id === id);
    if (!p) return;
    editId = id;
    draft = structuredClone($state.snapshot(p.data));
  }

  async function create() {
    const data: Persona = { name: store.settings.user_name || 'User', description: '' };
    const r = await api.create('persona', data);
    store.personas = [{ id: r.id, updated_at: r.updated_at, data }, ...store.personas];
    if (!store.settings.active_persona) activate(r.id);
    edit(r.id);
  }

  async function save() {
    if (!editId) return;
    await api.save('persona', editId, $state.snapshot(draft));
    const i = store.personas.findIndex((x) => x.id === editId);
    store.personas[i] = { ...store.personas[i], data: structuredClone($state.snapshot(draft)) };
    editId = null;
  }

  async function remove(id: string) {
    if (!confirm('Delete this persona?')) return;
    await api.remove('persona', id);
    store.personas = store.personas.filter((x) => x.id !== id);
    if (store.settings.active_persona === id) activate(undefined);
    editId = null;
  }

  function activate(id: string | undefined) {
    store.settings.active_persona = id;
    store.saveSettings();
  }

  async function avatar() {
    const [f] = await pickFile('image/*');
    if (!f) return;
    draft.avatar = (await api.uploadBlob(f)).id;
  }
</script>

<h2>Personas</h2>
<p class="hint">Your identity in chats. The active persona's name replaces {'{{user}}'} and its description is added to the prompt.</p>

{#if editId}
  <div class="row field">
    {#if draft.avatar}<img class="avatar" src={blobUrl(draft.avatar)} alt="" width="72" height="72" />{/if}
    <button onclick={avatar}>Change avatar</button>
  </div>
  <label class="field"><span>Name</span><input type="text" bind:value={draft.name} /></label>
  <label class="field"><span>Description</span><textarea rows="8" bind:value={draft.description}></textarea></label>
  <div class="row">
    <button class="primary" onclick={save}>Save</button>
    <button onclick={() => (editId = null)}>Cancel</button>
    <span class="grow"></span>
    <button class="ghost danger" onclick={() => remove(editId!)}>Delete</button>
  </div>
{:else}
  <label class="field"><span>Default name (when no persona is active)</span>
    <input type="text" bind:value={store.settings.user_name} onchange={() => store.saveSettings()} /></label>
  <button onclick={create}>New persona</button>
  <div class="list">
    {#each store.personas as p (p.id)}
      <div class="prow row card" class:active={store.settings.active_persona === p.id}>
        {#if p.data.avatar}<img class="avatar" src={blobUrl(p.data.avatar)} alt="" width="44" height="44" />{/if}
        <div class="grow">
          <strong>{p.data.name}</strong>
          <div class="muted small clip">{p.data.description}</div>
        </div>
        {#if store.settings.active_persona === p.id}
          <button class="small" onclick={() => activate(undefined)}>Active ✓</button>
        {:else}
          <button class="small" onclick={() => activate(p.id)}>Use</button>
        {/if}
        <button class="small ghost" onclick={() => edit(p.id)}>Edit</button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .list {
    margin-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .prow.active {
    border-color: var(--accent);
  }
  .avatar {
    width: 44px;
    height: 44px;
  }
  .field .avatar {
    width: 72px;
    height: 72px;
  }
  .clip {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
</style>
