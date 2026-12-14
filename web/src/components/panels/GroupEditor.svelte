<script lang="ts">
  import { api, blobUrl } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import type { Group } from '../../lib/types';

  let g = $state<Group | null>(null);
  let id = $state('');
  let add = $state('');

  $effect(() => {
    const target = store.editingGroupId;
    if (!target || target === id) return;
    id = target;
    const doc = store.groups.find((x) => x.id === target);
    g = doc ? structuredClone($state.snapshot(doc.data)) : null;
  });

  const charOf = (cid: string) => store.characters.find((c) => c.id === cid);

  async function save() {
    if (!g) return;
    const data = $state.snapshot(g) as Group;
    await api.save('group', id, data);
    const i = store.groups.findIndex((x) => x.id === id);
    store.groups[i] = { ...store.groups[i], data };
    if (store.group?.id === id) await store.openGroup(id, store.chat?.id);
    store.toast('Saved', 'ok');
  }

  async function remove() {
    if (!confirm('Delete this group and its chats?')) return;
    await api.remove('group', id);
    store.groups = store.groups.filter((x) => x.id !== id);
    if (store.group?.id === id) store.closeChat();
    store.panel = 'characters';
  }

  function move(i: number, d: number) {
    if (!g) return;
    const j = i + d;
    if (j < 0 || j >= g.members.length) return;
    [g.members[i], g.members[j]] = [g.members[j], g.members[i]];
  }
</script>

{#if g}
  <button class="ghost small" onclick={() => (store.panel = 'characters')}>← Characters</button>
  <h2 style="margin-top:10px">Group</h2>
  <label class="field"><span>Name</span><input type="text" bind:value={g.name} /></label>
  <label class="field"><span>Who replies</span>
    <select bind:value={g.strategy}>
      <option value="natural">Natural (mentioned characters, else by talkativeness)</option>
      <option value="list">Everyone, in order</option>
      <option value="manual">Manual (pick who speaks)</option>
    </select>
  </label>
  <span class="label">Members</span>
  {#each g.members as m, i (m)}
    <div class="row mrow">
      {#if charOf(m)?.data.avatar}<img class="avatar" src={blobUrl(charOf(m)?.data.avatar)} alt="" width="32" height="32" />{/if}
      <span class="grow" class:muted={g.disabled.includes(m)}>{charOf(m)?.data.name ?? 'Missing character'}</span>
      <label class="check" style="margin:0" title="Muted members don't reply automatically">
        <input type="checkbox" checked={!g.disabled.includes(m)}
          onchange={(e) => (g!.disabled = (e.target as HTMLInputElement).checked ? g!.disabled.filter((x) => x !== m) : [...g!.disabled, m])} />
      </label>
      <button class="icon" onclick={() => move(i, -1)} aria-label="Move up">↑</button>
      <button class="icon" onclick={() => move(i, 1)} aria-label="Move down">↓</button>
      <button class="icon" onclick={() => (g!.members = g!.members.filter((x) => x !== m))} aria-label="Remove">✕</button>
    </div>
  {/each}
  <div class="row field" style="margin-top:8px">
    <select bind:value={add} class="grow">
      <option value="">Add a character…</option>
      {#each store.characters.filter((c) => !g!.members.includes(c.id)) as c (c.id)}<option value={c.id}>{c.data.name}</option>{/each}
    </select>
    <button onclick={() => { if (add) { g!.members.push(add); add = ''; } }}>Add</button>
  </div>
  <div class="row">
    <button class="primary" onclick={save}>Save</button>
    <button onclick={() => save().then(() => store.openGroup(id))}>Save & open</button>
    <span class="grow"></span>
    <button class="ghost danger" onclick={remove}>Delete</button>
  </div>
{/if}

<style>
  .mrow {
    padding: 4px 0;
  }
  .avatar {
    width: 32px;
    height: 32px;
  }
</style>
