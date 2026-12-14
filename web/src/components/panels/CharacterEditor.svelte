<script lang="ts">
  import { api, blobUrl, download, pickFile } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import { estimateTokens } from '../../lib/tokens';
  import { importEntries } from '../../lib/worldinfo';
  import type { Character } from '../../lib/types';

  let c = $state<Character | null>(null);
  let id = $state('');
  let dirty = $state(false);
  let updating = $state(false);

  $effect(() => {
    const target = store.editingCharId;
    if (!target || target === id) return;
    id = target;
    api.doc<Character>('character', target).then((d) => {
      c = d.data;
      c.alternate_greetings ??= [];
      c.tags ??= [];
      c.extensions ??= {};
      dirty = false;
    }).catch((e) => store.fail(e));
  });

  let tokens = $derived(
    c ? estimateTokens([c.description, c.personality, c.scenario, c.mes_example, c.system_prompt, c.post_history_instructions].join('\n')) : 0,
  );

  async function save() {
    if (!c) return;
    await store.saveCharacter(id, $state.snapshot(c) as Character);
    dirty = false;
    store.toast('Saved', 'ok');
  }

  async function avatar() {
    const [f] = await pickFile('image/*');
    if (!f || !c) return;
    c.avatar = (await api.uploadBlob(f)).id;
    dirty = true;
  }

  async function remove() {
    if (!c || !confirm(`Delete ${c.name} and all their chats?`)) return;
    await store.deleteCharacter(id);
    store.panel = 'characters';
    store.editingCharId = null;
    id = '';
  }

  async function duplicate() {
    if (!c) return;
    const data = { ...$state.snapshot(c), name: c.name + ' (copy)' };
    delete data.chub;
    const r = await api.create('character', data);
    await store.refreshCharacters();
    store.editingCharId = r.id;
  }

  async function updateFromChub() {
    if (!c?.chub) return;
    if (!confirm('Replace this character\'s definition with the latest version from chub.ai? Chats are kept.')) return;
    updating = true;
    try {
      await api.post('/chub/import', { path: c.chub.full_path, id });
      const d = await api.doc<Character>('character', id);
      c = d.data;
      await store.refreshCharacters();
      if (store.char?.id === id) store.char = d;
      store.toast('Updated from chub.ai', 'ok');
    } catch (e) {
      store.fail(e);
    } finally {
      updating = false;
    }
  }

  async function bookToWorld() {
    if (!c?.character_book) return;
    const r = await api.create('world', { name: c.character_book.name || `${c.name} lore`, entries: importEntries(c.character_book) });
    await store.refreshWorlds();
    store.toast('Lorebook created. The embedded book still applies; remove it below if you link the new one instead.', 'ok');
    c.world_ids = [...(c.world_ids ?? []), r.id];
    dirty = true;
  }

  function toggleWorld(wid: string, on: boolean) {
    if (!c) return;
    const s = new Set(c.world_ids ?? []);
    if (on) s.add(wid);
    else s.delete(wid);
    c.world_ids = [...s];
    dirty = true;
  }
</script>

{#if !c}
  <p class="muted">Loading…</p>
{:else}
  <div class="row head">
    <button class="ghost small" onclick={() => (store.panel = 'characters')}>← Characters</button>
    <span class="grow"></span>
    <span class="muted small">~{tokens} tokens</span>
  </div>
  <div class="top row" oninput={() => (dirty = true)} role="group">
    <button class="av ghost" onclick={avatar} title="Change avatar">
      {#if c.avatar}<img src={blobUrl(c.avatar)} alt="" />{:else}<span class="muted small">Add avatar</span>{/if}
    </button>
    <div class="grow">
      <label class="field"><span>Name</span><input type="text" bind:value={c.name} /></label>
      <div class="row wrap">
        <button class="primary" onclick={save} disabled={!dirty}>Save</button>
        <button onclick={() => store.openCharacter(id)}>Chat</button>
        <button onclick={() => download(`/api/characters/${id}/export.png`)}>PNG</button>
        <button onclick={() => download(`/api/characters/${id}/export.json`)}>JSON</button>
        <button onclick={duplicate}>Duplicate</button>
        {#if c.chub}<button onclick={updateFromChub} disabled={updating}>{updating ? 'Updating…' : 'Update from chub'}</button>{/if}
        <button class="ghost danger" onclick={remove}>Delete</button>
      </div>
    </div>
  </div>

  <div oninput={() => (dirty = true)} onchange={() => (dirty = true)} role="group">
    <label class="field"><span>Description</span><textarea rows="10" bind:value={c.description}></textarea></label>
    <label class="field"><span>First message</span><textarea rows="6" bind:value={c.first_mes}></textarea></label>
    <div class="field">
      <span class="label">Alternate greetings (shown as swipes on the first message)</span>
      {#each c.alternate_greetings as _, i}
        <div class="row" style="margin-bottom:6px">
          <textarea rows="3" class="grow" bind:value={c.alternate_greetings[i]}></textarea>
          <button class="icon" onclick={() => { c!.alternate_greetings.splice(i, 1); dirty = true; }} aria-label="Remove">✕</button>
        </div>
      {/each}
      <button class="small" onclick={() => { c!.alternate_greetings.push(''); dirty = true; }}>Add greeting</button>
    </div>
    <label class="field"><span>Personality summary</span><textarea rows="2" bind:value={c.personality}></textarea></label>
    <label class="field"><span>Scenario</span><textarea rows="3" bind:value={c.scenario}></textarea></label>
    <label class="field"><span>Example dialogue (separate blocks with &lt;START&gt;)</span><textarea rows="6" bind:value={c.mes_example}></textarea></label>
    <details class="field">
      <summary class="muted small">Prompt overrides</summary>
      <label class="field" style="margin-top:8px"><span>System prompt ({'{{original}}'} inserts the preset's)</span><textarea rows="3" bind:value={c.system_prompt}></textarea></label>
      <label class="field"><span>Post-history instructions</span><textarea rows="3" bind:value={c.post_history_instructions}></textarea></label>
      <label class="field"><span>Character note (inserted at depth)</span>
        <textarea rows="2" value={c.extensions.depth_prompt?.prompt ?? ''}
          oninput={(e) => (c!.extensions.depth_prompt = { depth: 4, role: 'system', ...(c!.extensions.depth_prompt ?? {}), prompt: (e.target as HTMLTextAreaElement).value })}></textarea></label>
      {#if c.extensions.depth_prompt}
        <label class="field"><span>Character note depth</span><input type="number" min="0" bind:value={c.extensions.depth_prompt.depth} /></label>
      {/if}
      <label class="field"><span>Talkativeness in groups (0–1)</span>
        <input type="number" min="0" max="1" step="0.05" value={c.extensions.talkativeness ?? 0.5}
          oninput={(e) => (c!.extensions.talkativeness = parseFloat((e.target as HTMLInputElement).value))} /></label>
    </details>
    <details class="field">
      <summary class="muted small">Lorebooks</summary>
      <div style="margin-top:8px">
        {#if c.character_book}
          <p class="small">Embedded lorebook with {importEntries(c.character_book).length} entries (always applies to this character).</p>
          <div class="row">
            <button class="small" onclick={bookToWorld}>Copy to editable lorebook</button>
            <button class="small ghost danger" onclick={() => { delete c!.character_book; dirty = true; }}>Remove embedded</button>
          </div>
        {/if}
        <span class="label" style="margin-top:8px">Linked lorebooks</span>
        {#each store.worlds as w (w.id)}
          <label class="check"><input type="checkbox" checked={c.world_ids?.includes(w.id)}
            onchange={(e) => toggleWorld(w.id, (e.target as HTMLInputElement).checked)} />{w.data.name}</label>
        {:else}<p class="muted small">No lorebooks.</p>{/each}
      </div>
    </details>
    <details class="field">
      <summary class="muted small">Metadata</summary>
      <label class="field" style="margin-top:8px"><span>Creator's notes</span><textarea rows="4" bind:value={c.creator_notes}></textarea></label>
      <label class="field"><span>Tags (comma separated)</span>
        <input type="text" value={c.tags.join(', ')} onchange={(e) => (c!.tags = (e.target as HTMLInputElement).value.split(',').map((s) => s.trim()).filter(Boolean))} /></label>
      <div class="grid2">
        <label class="field"><span>Creator</span><input type="text" bind:value={c.creator} /></label>
        <label class="field"><span>Version</span><input type="text" bind:value={c.character_version} /></label>
      </div>
    </details>
  </div>
  <button class="primary" onclick={save} disabled={!dirty}>Save</button>
{/if}

<style>
  .head {
    margin-bottom: 10px;
    padding-right: 36px;
  }
  .top {
    align-items: flex-start;
    gap: 14px;
    margin-bottom: 12px;
  }
  .av {
    width: 120px;
    height: 160px;
    padding: 0;
    overflow: hidden;
    background: var(--bg3);
    border-radius: 12px;
    flex-shrink: 0;
  }
  .av img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
