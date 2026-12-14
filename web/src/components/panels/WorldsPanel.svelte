<script lang="ts">
  import { api, downloadText, pickFile } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import { emptyEntry } from '../../lib/defaults';
  import { exportWorld, importEntries } from '../../lib/worldinfo';
  import type { World } from '../../lib/types';

  let openId = $state<string | null>(null);
  let w = $state<World | null>(null);
  let filter = $state('');
  let expanded = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let loaded = '';
  let lastJson = '';

  $effect(() => {
    if (openId === loaded) return;
    loaded = openId ?? '';
    const doc = store.worlds.find((x) => x.id === openId);
    w = doc ? structuredClone($state.snapshot(doc.data)) : null;
    lastJson = JSON.stringify(w);
  });

  $effect(() => {
    const snap = $state.snapshot(w);
    const id = openId;
    if (!snap || !id || loaded !== id) return;
    const json = JSON.stringify(snap);
    if (json === lastJson) return;
    lastJson = json;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        await api.save('world', id, { name: snap.name, description: snap.description, entries: snap.entries });
        const i = store.worlds.findIndex((x) => x.id === id);
        if (i >= 0) store.worlds[i] = { ...store.worlds[i], data: snap as World };
      } catch (e) {
        store.fail(e);
      }
    }, 600);
  });

  function toggleGlobal(id: string, on: boolean) {
    const s = new Set(store.settings.active_worlds);
    if (on) s.add(id);
    else s.delete(id);
    store.settings.active_worlds = [...s];
    store.saveSettings();
  }

  async function create() {
    const name = prompt('Lorebook name', 'New lorebook');
    if (!name) return;
    const r = await api.create('world', { name, entries: [] });
    await store.refreshWorlds();
    openId = r.id;
  }

  async function importFile() {
    const files = await pickFile('.json', true);
    for (const f of files) {
      try {
        const raw = JSON.parse(await f.text());
        const entries = importEntries(raw.entries ? raw : raw.data?.character_book ?? raw);
        await api.create('world', { name: raw.name || f.name.replace(/\.json$/, ''), entries });
      } catch (e) {
        store.fail(e);
      }
    }
    await store.refreshWorlds();
  }

  async function remove(id: string) {
    if (!confirm('Delete this lorebook?')) return;
    await api.remove('world', id);
    toggleGlobal(id, false);
    if (openId === id) openId = null;
    await store.refreshWorlds();
  }

  function addEntry() {
    if (!w) return;
    const e = emptyEntry();
    w.entries.unshift(e);
    expanded = e.id;
  }

  const csv = (s: string) => s.split(',').map((x) => x.trim()).filter(Boolean);

  let shownEntries = $derived(
    w
      ? w.entries.filter(
          (e) => !filter || (e.comment + ' ' + e.keys.join(' ') + ' ' + e.content).toLowerCase().includes(filter.toLowerCase()),
        )
      : [],
  );
</script>

{#if !w}
  <h2>World info</h2>
  <p class="hint">Lorebooks inject entries into the prompt when their keywords appear in recent messages. Checked books apply to every chat; others can be linked to a character or a chat.</p>
  <div class="row field">
    <button onclick={create}>New</button>
    <button onclick={importFile}>Import JSON</button>
  </div>
  {#each store.worlds as x (x.id)}
    <div class="wrow row">
      <input type="checkbox" title="Active in all chats" checked={store.settings.active_worlds.includes(x.id)}
        onchange={(e) => toggleGlobal(x.id, (e.target as HTMLInputElement).checked)} />
      <button class="ghost grow left" onclick={() => (openId = x.id)}>
        {x.data.name} <span class="muted small">· {x.data.entries.length} entries</span>
      </button>
      <button class="ghost small" onclick={() => downloadText(`${x.data.name}.json`, JSON.stringify(exportWorld(x.data), null, 2))}>Export</button>
      <button class="ghost small danger" onclick={() => remove(x.id)}>Delete</button>
    </div>
  {:else}
    <p class="muted">No lorebooks yet.</p>
  {/each}
  <h3>Scanning</h3>
  <label class="field"><span>Scan depth (recent messages)</span>
    <input type="number" min="1" max="50" bind:value={store.settings.wi_scan_depth} onchange={() => store.saveSettings()} /></label>
  <label class="field"><span>Token budget for entries</span>
    <input type="number" min="0" step="128" bind:value={store.settings.wi_budget} onchange={() => store.saveSettings()} /></label>
  <label class="check"><input type="checkbox" bind:checked={store.settings.wi_recursive} onchange={() => store.saveSettings()} /> Recursive scanning</label>
{:else}
  <button class="ghost small" onclick={() => (openId = null)}>← All lorebooks</button>
  <label class="field" style="margin-top:10px"><span>Name</span><input type="text" bind:value={w.name} /></label>
  <div class="row field">
    <input type="search" placeholder="Filter entries" bind:value={filter} class="grow" />
    <button onclick={addEntry}>Add entry</button>
  </div>
  {#each shownEntries as e (e.id)}
    <div class="entry card" class:off={!e.enabled}>
      <div class="row">
        <input type="checkbox" bind:checked={e.enabled} title="Enabled" />
        <button class="ghost grow left" onclick={() => (expanded = expanded === e.id ? null : e.id)}>
          {e.comment || e.keys.join(', ') || '(untitled)'}
          {#if e.constant}<span class="tag">constant</span>{/if}
        </button>
      </div>
      {#if expanded === e.id}
        <label class="field"><span>Title / memo</span><input type="text" bind:value={e.comment} /></label>
        <label class="field"><span>Keywords (comma separated, /regex/ allowed)</span>
          <input type="text" value={e.keys.join(', ')} onchange={(ev) => (e.keys = csv((ev.target as HTMLInputElement).value))} /></label>
        <div class="grid2">
          <label class="field"><span>Secondary keys</span>
            <input type="text" value={e.secondary.join(', ')} onchange={(ev) => (e.secondary = csv((ev.target as HTMLInputElement).value))} /></label>
          <label class="field"><span>Secondary logic</span>
            <select bind:value={e.logic}>
              <option value="and_any">AND any</option><option value="and_all">AND all</option>
              <option value="not_any">NOT any</option><option value="not_all">NOT all</option>
            </select></label>
        </div>
        <label class="field"><span>Content</span><textarea rows="5" bind:value={e.content}></textarea></label>
        <div class="grid2">
          <label class="field"><span>Position</span>
            <select bind:value={e.position}>
              <option value="before">Before character</option><option value="after">After character</option>
              <option value="an_top">Above author's note</option><option value="an_bottom">Below author's note</option>
              <option value="depth">At depth</option>
            </select></label>
          <label class="field"><span>Order</span><input type="number" bind:value={e.order} /></label>
          {#if e.position === 'depth'}
            <label class="field"><span>Depth</span><input type="number" min="0" bind:value={e.depth} /></label>
            <label class="field"><span>Role</span>
              <select bind:value={e.role}><option value="system">System</option><option value="user">User</option><option value="assistant">Assistant</option></select></label>
          {/if}
          <label class="field"><span>Probability %</span><input type="number" min="0" max="100" bind:value={e.probability} /></label>
        </div>
        <div class="row wrap">
          <label class="check"><input type="checkbox" bind:checked={e.constant} /> Always on</label>
          <label class="check"><input type="checkbox" bind:checked={e.case_sensitive} /> Case sensitive</label>
          <label class="check"><input type="checkbox" bind:checked={e.whole_words} /> Whole words</label>
        </div>
        <button class="ghost small danger" onclick={() => (w!.entries = w!.entries.filter((x) => x.id !== e.id))}>Delete entry</button>
      {/if}
    </div>
  {/each}
{/if}

<style>
  .wrow {
    padding: 2px 0;
  }
  .left {
    text-align: left;
  }
  .entry {
    margin-bottom: 8px;
    padding: 6px 10px;
  }
  .entry.off {
    opacity: 0.6;
  }
</style>
