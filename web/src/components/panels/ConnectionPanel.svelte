<script lang="ts">
  import { api } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import { CONNECTION_TEMPLATES, newConnection } from '../../lib/defaults';
  import type { Connection } from '../../lib/types';

  let selectedId = $state(store.connection?.id ?? '');
  let draft = $state<Connection | null>(null);
  let apiKey = $state('');
  let models = $state<string[]>([]);
  let loadingModels = $state(false);
  let template = $state('DeepSeek');
  let headersText = $state('');
  let extraText = $state('');
  let dirty = $state(false);

  $effect(() => {
    const c = store.connections.find((x) => x.id === selectedId);
    draft = c ? structuredClone($state.snapshot(c.data)) : null;
    headersText = c?.data.headers ? JSON.stringify(c.data.headers, null, 2) : '';
    extraText = c?.data.extra_body ? JSON.stringify(c.data.extra_body, null, 2) : '';
    apiKey = '';
    models = [];
    dirty = false;
  });

  async function add() {
    const data = newConnection(template);
    const r = await api.create('connection', data);
    store.connections = [{ id: r.id, updated_at: r.updated_at, data }, ...store.connections];
    selectedId = r.id;
    store.settings.active_connection = r.id;
    store.saveSettings();
  }

  function parseJson(t: string, label: string) {
    if (!t.trim()) return undefined;
    try {
      return JSON.parse(t);
    } catch {
      throw new Error(`${label} is not valid JSON`);
    }
  }

  async function save() {
    if (!draft) return;
    try {
      const data: Connection = {
        ...$state.snapshot(draft),
        headers: parseJson(headersText, 'Headers'),
        extra_body: parseJson(extraText, 'Extra body'),
      };
      delete data.has_key;
      if (apiKey) data.api_key = apiKey;
      await api.save('connection', selectedId, data);
      store.connections = await api.list<Connection>('connection');
      apiKey = '';
      dirty = false;
      store.toast('Connection saved', 'ok');
    } catch (e) {
      store.fail(e);
    }
  }

  async function clearKey() {
    if (!draft) return;
    await api.save('connection', selectedId, { ...$state.snapshot(draft), api_key: '' });
    store.connections = await api.list<Connection>('connection');
  }

  async function loadModels() {
    if (dirty || apiKey) await save();
    loadingModels = true;
    try {
      models = (await api.get<string[]>(`/connections/${selectedId}/models`)).sort();
      store.toast(`Connected. ${models.length} models available.`, 'ok');
    } catch (e) {
      store.fail(e);
    } finally {
      loadingModels = false;
    }
  }

  async function remove() {
    if (!confirm('Delete this connection?')) return;
    await api.remove('connection', selectedId);
    store.connections = store.connections.filter((c) => c.id !== selectedId);
    selectedId = store.connections[0]?.id ?? '';
  }

  function activate() {
    store.settings.active_connection = selectedId;
    store.saveSettings();
  }
</script>

<h2>API connection</h2>

<div class="row field">
  <select bind:value={selectedId} class="grow">
    {#each store.connections as c (c.id)}
      <option value={c.id}>{c.data.name}{c.id === store.connection?.id ? ' (active)' : ''}</option>
    {/each}
    {#if !store.connections.length}<option value="">No connections</option>{/if}
  </select>
  {#if selectedId && selectedId !== store.connection?.id}
    <button class="primary" onclick={activate}>Use</button>
  {/if}
</div>

<div class="row field">
  <select bind:value={template} class="grow">
    {#each Object.keys(CONNECTION_TEMPLATES) as t}<option>{t}</option>{/each}
  </select>
  <button onclick={add}>Add</button>
</div>

{#if draft}
  <hr />
  <div oninput={() => (dirty = true)} onchange={() => (dirty = true)} role="group">
    <label class="field"><span>Name</span><input type="text" bind:value={draft.name} /></label>
    <label class="field"><span>Type</span>
      <select bind:value={draft.type}>
        <option value="openai">Chat completion (OpenAI-compatible)</option>
        <option value="anthropic">Anthropic Claude</option>
        <option value="openai-text">Text completion (OpenAI-compatible /completions)</option>
      </select>
    </label>
    <label class="field"><span>Base URL</span><input type="url" bind:value={draft.base_url} placeholder="https://api.deepseek.com/v1" /></label>
    <label class="field">
      <span>API key {store.connections.find((c) => c.id === selectedId)?.data.has_key ? '(saved, stored on server only)' : ''}</span>
      <input type="password" bind:value={apiKey} placeholder="Leave empty to keep the saved key" autocomplete="off" />
    </label>
    <label class="field"><span>Model</span>
      <input type="text" bind:value={draft.model} list="model-list" placeholder="deepseek-chat" />
      <datalist id="model-list">{#each models as m}<option value={m}></option>{/each}</datalist>
    </label>
    <div class="row field">
      <button onclick={loadModels} disabled={loadingModels}>{loadingModels ? 'Checking…' : 'Test & list models'}</button>
      {#if store.connections.find((c) => c.id === selectedId)?.data.has_key}
        <button class="ghost danger" onclick={clearKey}>Remove key</button>
      {/if}
    </div>
    <details>
      <summary class="muted small">Advanced</summary>
      <label class="check" style="margin-top:10px">
        <input type="checkbox" bind:checked={draft.usage_in_stream} /> Request token usage when streaming
      </label>
      <label class="field"><span>Extra headers (JSON)</span><textarea rows="3" bind:value={headersText} placeholder={'{"HTTP-Referer": "..."}'}></textarea></label>
      <label class="field"><span>Extra body fields (JSON, merged into every request)</span><textarea rows="3" bind:value={extraText} placeholder={'{"provider": {"order": ["DeepSeek"]}}'}></textarea></label>
    </details>
  </div>
  <div class="row" style="margin-top:12px">
    <button class="primary" onclick={save} disabled={!dirty && !apiKey}>Save</button>
    <span class="grow"></span>
    <button class="ghost danger" onclick={remove}>Delete</button>
  </div>
  <p class="hint">Keys never leave the server. Model lists are fetched only when you press the button.</p>
{/if}
