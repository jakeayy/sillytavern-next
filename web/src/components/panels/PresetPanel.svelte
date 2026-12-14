<script lang="ts">
  import { api, downloadText, pickFile } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import { defaultPreset, INSTRUCT_TEMPLATES, DEFAULT_STORY_STRING } from '../../lib/defaults';
  import type { Preset } from '../../lib/types';
  import NumField from '../NumField.svelte';

  let id = $state(store.settings.active_preset ?? store.presets[0]?.id ?? '');
  let p = $state<Preset>(defaultPreset());
  let loadedId = '';
  let lastJson = '';
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopText = $state('');

  $effect(() => {
    if (id === loadedId) return;
    const doc = store.presets.find((x) => x.id === id);
    if (!doc) return;
    loadedId = id;
    p = structuredClone($state.snapshot(doc.data));
    lastJson = JSON.stringify(p);
    stopText = (p.stop ?? []).map((s) => JSON.stringify(s)).join('\n');
  });

  $effect(() => {
    // Autosave any edit.
    const snap = $state.snapshot(p);
    if (!loadedId || loadedId !== id) return;
    const json = JSON.stringify(snap);
    if (json === lastJson) return;
    lastJson = json;
    clearTimeout(timer);
    timer = setTimeout(() => store.savePreset(id, snap as Preset).catch((e) => store.fail(e)), 500);
  });

  function select(newId: string) {
    id = newId;
    store.settings.active_preset = newId;
    store.saveSettings();
  }

  async function create(base?: Preset) {
    const name = prompt('Preset name', base ? base.name + ' copy' : 'New preset');
    if (!name) return;
    const data = { ...(base ? structuredClone($state.snapshot(base)) : defaultPreset()), name };
    const r = await api.create('preset', data);
    store.presets = [...store.presets, { id: r.id, updated_at: r.updated_at, data }];
    select(r.id);
  }

  async function remove() {
    if (store.presets.length < 2) return store.toast('Keep at least one preset', 'error');
    if (!confirm(`Delete preset "${p.name}"?`)) return;
    await api.remove('preset', id);
    store.presets = store.presets.filter((x) => x.id !== id);
    select(store.presets[0].id);
  }

  async function importPreset() {
    const [f] = await pickFile('.json');
    if (!f) return;
    try {
      const raw = JSON.parse(await f.text());
      const data: Preset = { ...defaultPreset(raw.name ?? f.name.replace(/\.json$/, '')), ...pickKnown(raw) };
      const r = await api.create('preset', data);
      store.presets = [...store.presets, { id: r.id, updated_at: r.updated_at, data }];
      select(r.id);
    } catch (e) {
      store.fail(e);
    }
  }

  /** Accepts our own presets and common fields of SillyTavern chat-completion presets. */
  function pickKnown(raw: any): Partial<Preset> {
    const out: Partial<Preset> = {};
    const base = defaultPreset();
    for (const k of Object.keys(base) as (keyof Preset)[]) if (k in raw) (out as any)[k] = raw[k];
    if (raw.openai_max_tokens) out.max_tokens = raw.openai_max_tokens;
    if (raw.openai_max_context) out.context_size = raw.openai_max_context;
    if (raw.temp_openai !== undefined) out.temperature = raw.temp_openai;
    if (raw.top_p_openai !== undefined) out.top_p = raw.top_p_openai;
    if (Array.isArray(raw.prompts)) {
      const get = (ident: string) => raw.prompts.find((x: any) => x.identifier === ident)?.content;
      if (get('main')) out.main_prompt = get('main');
      if (get('jailbreak')) out.post_history_prompt = get('jailbreak');
      if (get('nsfw')) out.aux_prompt = get('nsfw');
    }
    if (raw.assistant_prefill) out.prefill = raw.assistant_prefill;
    return out;
  }

  function applyInstruct(name: string) {
    const t = INSTRUCT_TEMPLATES[name];
    if (t) p.instruct = { ...p.instruct, ...structuredClone(t) };
  }

  function parseStops() {
    p.stop = stopText
      .split('\n')
      .filter((l) => l.trim())
      .map((l) => {
        try {
          const v = JSON.parse(l);
          return typeof v === 'string' ? v : l;
        } catch {
          return l;
        }
      });
  }

  let isText = $derived(store.connection?.data.type === 'openai-text');
  let isClaude = $derived(store.connection?.data.type === 'anthropic');
</script>

<h2>Generation & prompts</h2>

<div class="row field">
  <select class="grow" value={id} onchange={(e) => select((e.target as HTMLSelectElement).value)}>
    {#each store.presets as x (x.id)}<option value={x.id}>{x.data.name}</option>{/each}
  </select>
</div>
<div class="row wrap field">
  <button class="small" onclick={() => create()}>New</button>
  <button class="small" onclick={() => create(p)}>Duplicate</button>
  <button class="small" onclick={() => { const n = prompt('Rename preset', p.name); if (n) p.name = n; }}>Rename</button>
  <button class="small" onclick={importPreset}>Import</button>
  <button class="small" onclick={() => downloadText(`${p.name}.json`, JSON.stringify(p, null, 2))}>Export</button>
  <button class="small ghost danger" onclick={remove}>Delete</button>
</div>

<h3>Response</h3>
<NumField label="Max response tokens" bind:value={p.max_tokens} min={64} max={16384} step={1}
  hint="A ceiling, not a target: you only pay for tokens actually generated. Too low cuts replies off." />
<NumField label="Context size (tokens)" bind:value={p.context_size} min={1024} max={200000} step={256}
  hint="Bigger context sends more chat history every request, which costs more." />
<label class="check"><input type="checkbox" bind:checked={p.stream} /> Stream responses</label>

<h3>Cut-off replies & cost</h3>
<label class="check"><input type="checkbox" bind:checked={p.trim_incomplete} /> Trim to last full sentence when a reply hits the limit</label>
<NumField label="Auto-continue when cut off (times)" bind:value={p.auto_continue} min={0} max={3} step={1}
  hint="Each continuation re-sends the prompt (mostly cache hits on DeepSeek). 0 = off; use the Continue button instead." />
<NumField label="History trim step (messages)" bind:value={p.trim_step} min={1} max={40} step={1}
  hint="When the context is full, old messages are dropped in batches so the prompt start stays identical across turns and provider prompt caching keeps working." />
<label class="check"><input type="checkbox" bind:checked={p.stop_on_user_name} /> Stop when the model starts writing as you ("\n{store.userName}:")</label>

<h3>Samplers</h3>
<p class="hint">Unchecked samplers are not sent, so the provider default applies.</p>
<NumField label="Temperature" bind:value={p.temperature} min={0} max={2} nullable fallback={1} />
<NumField label="Top P" bind:value={p.top_p} min={0} max={1} nullable fallback={0.95} />
{#if !isClaude}
  <NumField label="Frequency penalty" bind:value={p.frequency_penalty} min={-2} max={2} nullable fallback={0} />
  <NumField label="Presence penalty" bind:value={p.presence_penalty} min={-2} max={2} nullable fallback={0} />
{/if}
<NumField label="Top K" bind:value={p.top_k} min={0} max={200} step={1} nullable fallback={40}
  hint="Not supported by OpenAI or DeepSeek; works with OpenRouter, Claude and local backends." />
{#if !isClaude}
  <NumField label="Min P" bind:value={p.min_p} min={0} max={1} nullable fallback={0.05} />
  <NumField label="Repetition penalty" bind:value={p.repetition_penalty} min={1} max={2} nullable fallback={1.05} />
  <NumField label="Seed" bind:value={p.seed} min={0} max={999999} step={1} nullable fallback={1} />
  <label class="field"><span>Reasoning effort</span>
    <select bind:value={p.reasoning_effort}>
      <option value={null}>(don't send)</option><option>minimal</option><option>low</option><option>medium</option><option>high</option>
    </select>
  </label>
{:else}
  <NumField label="Extended thinking budget" bind:value={p.thinking_budget} min={1024} max={32000} step={256} nullable fallback={2048}
    hint="Thinking tokens are billed as output on top of max response tokens." />
{/if}
<label class="field"><span>Custom stop strings (one per line, JSON strings allowed)</span>
  <textarea rows="2" bind:value={stopText} onchange={parseStops}></textarea>
</label>
<label class="field"><span>Extra request JSON</span>
  <textarea rows="2" bind:value={p.extra_json} placeholder={'{"provider": {"sort": "price"}}'}></textarea>
</label>

<h3>Prompts</h3>
<label class="field"><span>Main prompt</span><textarea rows="4" bind:value={p.main_prompt}></textarea></label>
<label class="check"><input type="checkbox" bind:checked={p.prefer_char_prompt} /> Use the character's system prompt when it has one</label>
<label class="field"><span>Auxiliary prompt (after main)</span><textarea rows="2" bind:value={p.aux_prompt}></textarea></label>
<label class="field"><span>Post-history instructions</span><textarea rows="3" bind:value={p.post_history_prompt}></textarea></label>
<label class="check"><input type="checkbox" bind:checked={p.prefer_char_post} /> Use the character's post-history instructions when it has them</label>
<label class="field"><span>Assistant prefill {isClaude ? '' : '(Claude and text completion only)'}</span><textarea rows="2" bind:value={p.prefill}></textarea></label>
<label class="field"><span>Example dialogue</span>
  <select bind:value={p.example_mode}>
    <option value="system">In the system prompt</option>
    <option value="messages">As separate messages</option>
    <option value="none">Don't send</option>
  </select>
</label>
<label class="field"><span>Character names in messages</span>
  <select bind:value={p.names_in_messages}>
    <option value="group">Group chats only</option><option value="always">Always</option><option value="never">Never</option>
  </select>
</label>
<details>
  <summary class="muted small">Utility prompts</summary>
  <label class="field" style="margin-top:8px"><span>Continue nudge</span><textarea rows="2" bind:value={p.continue_nudge}></textarea></label>
  <label class="field"><span>Impersonate prompt</span><textarea rows="2" bind:value={p.impersonate_prompt}></textarea></label>
  <label class="field"><span>Group nudge</span><textarea rows="2" bind:value={p.group_nudge}></textarea></label>
</details>

{#if isText}
  <h3>Text completion</h3>
  <label class="check"><input type="checkbox" bind:checked={p.instruct.enabled} /> Instruct mode</label>
  {#if p.instruct.enabled}
    <label class="field"><span>Template</span>
      <select value={p.instruct.name} onchange={(e) => applyInstruct((e.target as HTMLSelectElement).value)}>
        {#each Object.keys(INSTRUCT_TEMPLATES) as t}<option>{t}</option>{/each}
        {#if !INSTRUCT_TEMPLATES[p.instruct.name]}<option>{p.instruct.name}</option>{/if}
      </select>
    </label>
    <label class="check"><input type="checkbox" bind:checked={p.instruct.names} /> Include names</label>
    <details>
      <summary class="muted small">Sequences</summary>
      {#each ['system_prefix', 'system_suffix', 'input_prefix', 'input_suffix', 'output_prefix', 'output_suffix'] as k}
        <label class="field"><span>{k}</span><textarea rows="1" bind:value={(p.instruct as any)[k]}></textarea></label>
      {/each}
    </details>
  {/if}
  <label class="field"><span>Story string</span><textarea rows="6" bind:value={p.story_string}></textarea></label>
  <button class="small" onclick={() => (p.story_string = DEFAULT_STORY_STRING)}>Reset story string</button>
{/if}
