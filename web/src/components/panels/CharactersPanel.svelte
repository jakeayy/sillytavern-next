<script lang="ts">
  import { api, blobUrl, pickFile } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import { emptyCharacter } from '../../lib/defaults';
  import type { Group } from '../../lib/types';

  let q = $state('');
  let sort = $state<'name' | 'recent' | 'fav'>('recent');
  let tag = $state('');
  let tab = $state<'chars' | 'groups'>('chars');

  let allTags = $derived([...new Set(store.characters.flatMap((c) => c.data.tags ?? []))].sort());

  let list = $derived.by(() => {
    const ql = q.toLowerCase();
    let l = store.characters.filter(
      (c) =>
        (!ql || c.data.name.toLowerCase().includes(ql) || (c.data.creator ?? '').toLowerCase().includes(ql)) &&
        (!tag || c.data.tags?.includes(tag)),
    );
    l = [...l].sort((a, b) => {
      if (sort === 'name') return a.data.name.localeCompare(b.data.name);
      if (sort === 'fav') return Number(!!b.data.fav) - Number(!!a.data.fav) || a.data.name.localeCompare(b.data.name);
      return b.updated_at - a.updated_at;
    });
    return l;
  });

  async function importFiles() {
    const files = await pickFile('.png,.json,.webp,image/png,application/json', true);
    let n = 0;
    for (const f of files) {
      try {
        await api.post('/characters/import', f);
        n++;
      } catch (e) {
        store.toast(`${f.name}: ${(e as Error).message}`, 'error');
      }
    }
    if (n) store.toast(`Imported ${n} character${n > 1 ? 's' : ''}`, 'ok');
    await store.refreshCharacters();
  }

  async function create() {
    const data = { ...emptyCharacter(), name: 'New character' };
    const r = await api.create('character', data);
    await store.refreshCharacters();
    store.editingCharId = r.id;
    store.panel = 'charedit';
  }

  async function createGroup() {
    const data: Group = { name: 'New group', members: [], disabled: [], strategy: 'natural' };
    const r = await api.create('group', data);
    store.groups = [{ id: r.id, updated_at: r.updated_at, data }, ...store.groups];
    store.editingGroupId = r.id;
    store.panel = 'groupedit';
  }

  async function toggleFav(id: string) {
    const doc = await api.doc<any>('character', id);
    doc.data.fav = !doc.data.fav;
    await store.saveCharacter(id, doc.data);
  }
</script>

<h2>Characters</h2>
<div class="row field">
  <button class:primary={tab === 'chars'} onclick={() => (tab = 'chars')}>Characters ({store.characters.length})</button>
  <button class:primary={tab === 'groups'} onclick={() => (tab = 'groups')}>Groups ({store.groups.length})</button>
</div>

{#if tab === 'chars'}
  <div class="row field">
    <button onclick={create}>Create</button>
    <button onclick={importFiles}>Import PNG/JSON</button>
    <button onclick={() => (store.panel = 'chub')}>chub.ai</button>
  </div>
  <div class="row field">
    <input type="search" class="grow" placeholder="Search" bind:value={q} />
    <select bind:value={sort} style="width:auto">
      <option value="recent">Recent</option><option value="name">Name</option><option value="fav">Favorites</option>
    </select>
  </div>
  {#if allTags.length}
    <div class="tags field">
      {#each allTags.slice(0, 40) as t}
        <button class="tag" class:on={tag === t} onclick={() => (tag = tag === t ? '' : t)}>{t}</button>
      {/each}
    </div>
  {/if}
  <div class="list">
    {#each list as c (c.id)}
      <div class="crow" class:active={store.char?.id === c.id && !store.group}>
        <button class="ghost open" onclick={() => store.openCharacter(c.id)}>
          {#if c.data.avatar}
            <img class="avatar" src={blobUrl(c.data.avatar)} alt="" width="48" height="48" loading="lazy" />
          {:else}
            <div class="avatar ph">{c.data.name.slice(0, 1)}</div>
          {/if}
          <div class="grow info">
            <strong>{c.data.name}</strong>
            <div class="muted small clip">{c.data.creator_notes}</div>
          </div>
        </button>
        <button class="icon" class:active={c.data.fav} onclick={() => toggleFav(c.id)} aria-label="Favorite">★</button>
        <button class="icon" onclick={() => { store.editingCharId = c.id; store.panel = 'charedit'; }} aria-label="Edit">✎</button>
      </div>
    {:else}
      <p class="muted">No characters found.</p>
    {/each}
  </div>
{:else}
  <button class="field" onclick={createGroup}>Create group</button>
  <div class="list">
    {#each store.groups as g (g.id)}
      <div class="crow" class:active={store.group?.id === g.id}>
        <button class="ghost open" onclick={() => store.openGroup(g.id)}>
          <div class="grow info">
            <strong>{g.data.name}</strong>
            <div class="muted small">
              {g.data.members.map((m) => store.characters.find((c) => c.id === m)?.data.name ?? '?').join(', ') || 'No members'}
            </div>
          </div>
        </button>
        <button class="icon" onclick={() => { store.editingGroupId = g.id; store.panel = 'groupedit'; }} aria-label="Edit">✎</button>
      </div>
    {:else}
      <p class="muted">No groups yet.</p>
    {/each}
  </div>
{/if}

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .crow {
    display: flex;
    align-items: center;
    border-radius: 10px;
  }
  .crow.active {
    background: var(--bg3);
  }
  .open {
    flex: 1;
    display: flex;
    gap: 10px;
    align-items: center;
    text-align: left;
    min-width: 0;
    padding: 6px;
  }
  .info {
    min-width: 0;
  }
  .avatar {
    width: 48px;
    height: 48px;
  }
  .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    font-weight: 700;
  }
  .clip {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tags {
    max-height: 84px;
    overflow-y: auto;
  }
  .tags .tag {
    border: none;
    cursor: pointer;
  }
  .tags .tag.on {
    background: var(--accent);
    color: #fff;
  }
</style>
