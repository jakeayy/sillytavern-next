<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { store } from '../../lib/store.svelte';
  import { renderMarkdown } from '../../lib/markdown';
  import Modal from '../Modal.svelte';

  interface Node {
    id?: number;
    fullPath: string;
    name: string;
    tagline?: string;
    description?: string;
    topics?: string[];
    starCount?: number;
    nChats?: number;
    nTokens?: number;
    n_tokens?: number;
    avatar_url?: string;
    createdAt?: string;
    lastActivityAt?: string;
  }

  let ns = $state<'characters' | 'lorebooks'>('characters');
  let query = $state('');
  let tags = $state('');
  let excludeTags = $state('');
  let sort = $state('download_count');
  let page = $state(1);
  let nodes = $state<Node[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let error = $state('');
  let selected = $state<Node | null>(null);
  let importing = $state<string | null>(null);
  let direct = $state('');

  let imported = $derived(new Set(store.characters.map((c) => c.data.chub?.full_path).filter(Boolean)));

  async function search(reset = true) {
    if (reset) page = 1;
    loading = true;
    error = '';
    const q = new URLSearchParams({
      search: query,
      first: '24',
      page: String(page),
      sort,
      asc: 'false',
      nsfw: String(store.settings.chub_nsfw),
      nsfl: String(store.settings.chub_nsfw),
      include_forks: 'true',
      namespace: ns,
    });
    if (tags.trim()) q.set('tags', tags);
    if (excludeTags.trim()) q.set('exclude_tags', excludeTags);
    if (ns === 'characters') q.set('min_tokens', '50');
    try {
      const r = await api.get<any>('/chub/search?' + q);
      const data = r.data ?? r;
      const list: Node[] = data.nodes ?? [];
      nodes = reset ? list : [...nodes, ...list];
      total = data.count ?? nodes.length;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loading = false;
    }
  }

  async function more() {
    page += 1;
    await search(false);
  }

  const avatar = (n: Node) => n.avatar_url || `https://avatars.charhub.io/avatars/${n.fullPath}/avatar.webp`;
  const tokens = (n: Node) => n.nTokens ?? n.n_tokens;

  async function importPath(path: string, isLore = ns === 'lorebooks') {
    importing = path;
    try {
      const r = await api.post<any>('/chub/import', { path: isLore && !path.startsWith('lorebooks/') ? 'lorebooks/' + path : path });
      if (r.kind === 'world') {
        await store.refreshWorlds();
        store.toast(`Lorebook "${r.data.name}" imported`, 'ok');
      } else {
        await store.refreshCharacters();
        store.toast(`${r.data.name} imported`, 'ok');
        selected = null;
        await store.openCharacter(r.id);
      }
    } catch (e) {
      store.fail(e);
    } finally {
      importing = null;
    }
  }

  onMount(() => search());
</script>

<h2>chub.ai</h2>
<div class="row field">
  <select bind:value={ns} onchange={() => search()} style="width:auto">
    <option value="characters">Characters</option>
    <option value="lorebooks">Lorebooks</option>
  </select>
  <input type="search" class="grow" placeholder="Search" bind:value={query} onkeydown={(e) => e.key === 'Enter' && search()} />
  <button class="primary" onclick={() => search()}>Search</button>
</div>
<details class="field">
  <summary class="muted small">Filters</summary>
  <div class="grid2" style="margin-top:8px">
    <label class="field"><span>Tags (comma separated)</span><input type="text" bind:value={tags} /></label>
    <label class="field"><span>Exclude tags</span><input type="text" bind:value={excludeTags} /></label>
    <label class="field"><span>Sort</span>
      <select bind:value={sort}>
        <option value="download_count">Most downloaded</option>
        <option value="star_count">Most starred</option>
        <option value="trending_downloads">Trending</option>
        <option value="last_activity_at">Recently updated</option>
        <option value="created_at">Newest</option>
        <option value="rating">Top rated</option>
        <option value="n_tokens">Most tokens</option>
      </select>
    </label>
    <label class="check" style="align-self:end">
      <input type="checkbox" bind:checked={store.settings.chub_nsfw} onchange={() => store.saveSettings()} /> Show NSFW
    </label>
  </div>
  <button class="small" onclick={() => search()}>Apply</button>
</details>
<div class="row field">
  <input type="text" class="grow" placeholder="Import by chub URL or creator/name" bind:value={direct} />
  <button onclick={() => direct && importPath(direct.trim(), direct.includes('lorebooks/'))} disabled={!!importing}>Import</button>
</div>

{#if error}
  <p class="err">{error}</p>
  <p class="hint">chub.ai may block some server IPs. Importing by URL still needs the server to reach chub.ai.</p>
{/if}

<div class="grid">
  {#each nodes as n (n.fullPath)}
    <button class="node" onclick={() => (selected = n)}>
      <img src={avatar(n)} alt="" loading="lazy" referrerpolicy="no-referrer" />
      <div class="meta">
        <strong>{n.name}</strong>
        {#if n.tagline}<div class="small muted tl">{n.tagline}</div>{/if}
        <div class="tiny muted">
          ★ {n.starCount ?? 0}{#if tokens(n)} · {tokens(n)} tok{/if}
          {#if imported.has(n.fullPath)} · <span class="ok">imported</span>{/if}
        </div>
      </div>
    </button>
  {/each}
</div>
{#if loading}<p class="muted">Loading…</p>{/if}
{#if !loading && nodes.length < total}
  <button onclick={more} style="width:100%;margin-top:10px">Load more</button>
{/if}

{#if selected}
  <Modal title={selected.name} wide onclose={() => (selected = null)}>
    <div class="detail">
      <img src={avatar(selected)} alt="" referrerpolicy="no-referrer" />
      <div class="grow">
        <div class="muted small">by {selected.fullPath.split('/')[0]}</div>
        {#if selected.tagline}<p>{selected.tagline}</p>{/if}
        <div>{#each selected.topics ?? [] as t}<span class="tag">{t}</span>{/each}</div>
        <div class="row" style="margin:10px 0">
          <button class="primary" disabled={!!importing} onclick={() => importPath(selected!.fullPath)}>
            {importing ? 'Importing…' : imported.has(selected.fullPath) ? 'Import again' : 'Import'}
          </button>
          <a href={`https://chub.ai/${ns}/${selected.fullPath}`} target="_blank" rel="noopener noreferrer">Open on chub.ai</a>
        </div>
      </div>
    </div>
    {#if selected.description}
      <div class="mes-text desc">{@html renderMarkdown(selected.description)}</div>
    {/if}
  </Modal>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 10px;
  }
  .node {
    padding: 0;
    overflow: hidden;
    text-align: left;
    display: flex;
    flex-direction: column;
    background: var(--bg3);
  }
  .node img {
    width: 100%;
    aspect-ratio: 3 / 4;
    object-fit: cover;
    background: var(--bg4);
  }
  .meta {
    padding: 8px;
  }
  .tl {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .tiny {
    font-size: 0.75em;
    margin-top: 2px;
  }
  .ok {
    color: var(--ok);
  }
  .detail {
    display: flex;
    gap: 16px;
    flex-wrap: wrap;
  }
  .detail img {
    width: 180px;
    border-radius: 10px;
  }
  .desc {
    margin-top: 12px;
    max-height: 50vh;
    overflow-y: auto;
  }
</style>
