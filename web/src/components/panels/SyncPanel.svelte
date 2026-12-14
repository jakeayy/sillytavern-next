<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api, download, pickFile } from '../../lib/api';
  import { store } from '../../lib/store.svelte';

  let code = $state<string | null>(null);
  let expires = $state(0);
  let now = $state(Date.now());
  let remoteUrl = $state('');
  let remoteCode = $state('');
  let includeKeys = $state(false);
  let busy = $state(false);
  let result = $state('');

  const tick = setInterval(() => (now = Date.now()), 1000);
  onDestroy(() => clearInterval(tick));

  let left = $derived(Math.max(0, Math.floor((expires - now) / 1000)));
  let origin = location.origin;

  async function generate() {
    const r = await api.post<{ code: string; expires_in: number }>('/sync/code');
    code = r.code;
    expires = Date.now() + r.expires_in * 1000;
  }

  function parseInput() {
    // Accept "https://host#sync=CODE" pasted as one string.
    const m = remoteCode.match(/^(https?:\/\/[^\s#]+)#sync=([\w-]+)$/);
    if (m) {
      remoteUrl = m[1];
      remoteCode = m[2];
    }
  }

  async function run() {
    parseInput();
    busy = true;
    result = '';
    try {
      const r = await api.post<any>('/sync/run', { url: remoteUrl, code: remoteCode, include_secrets: includeKeys });
      result = `Received ${r.pulled.docs} items and ${r.pulled.blobs} images; sent ${r.pushed.docs} items and ${r.pushed.blobs} images.`;
      await store.loadAll();
    } catch (e) {
      store.fail(e);
    } finally {
      busy = false;
    }
  }

  async function restore() {
    const [f] = await pickFile('.gz,application/gzip');
    if (!f) return;
    try {
      const r = await api.post<any>('/backup', f);
      store.toast(`Restored ${r.docs} items`, 'ok');
      await store.loadAll();
    } catch (e) {
      store.fail(e);
    }
  }
</script>

<h2>Sync & backup</h2>

<h3>Share from this device</h3>
<p class="hint">
  A code lets another browser sign in to this server, or lets another SillyTavern Next server merge data with this one.
  Codes expire after 15 minutes and work once.
</p>
{#if code && left > 0}
  <div class="code card">
    <div class="big">{code}</div>
    <div class="muted small">Server: {origin}</div>
    <div class="muted small">Expires in {Math.floor(left / 60)}:{String(left % 60).padStart(2, '0')}</div>
    <button class="small" onclick={() => { navigator.clipboard?.writeText(`${origin}#sync=${code}`); store.toast('Copied', 'ok'); }}>
      Copy server + code
    </button>
  </div>
{:else}
  <button class="primary" onclick={generate}>Generate sync code</button>
{/if}

<h3>Merge with another server</h3>
<p class="hint">
  Generate a code on the other server, then enter it here. Chats, characters, lorebooks, personas, presets and images are merged
  both ways; the newest version of each item wins. The other server must be reachable from this one.
</p>
<label class="field"><span>Other server URL</span><input type="url" bind:value={remoteUrl} placeholder="https://tavern.example.com" /></label>
<label class="field"><span>Code</span><input type="text" bind:value={remoteCode} onchange={parseInput} placeholder="ABCDE-FGHJK" /></label>
<label class="check"><input type="checkbox" bind:checked={includeKeys} /> Also sync API keys</label>
<button class="primary" onclick={run} disabled={busy || !remoteCode || !remoteUrl}>{busy ? 'Syncing…' : 'Sync now'}</button>
{#if result}<p class="small">{result}</p>{/if}
<p class="hint">To use another device with this same server, just open this server's URL there and sign in with the code instead of the password.</p>

<h3>Backup</h3>
<div class="row">
  <button onclick={() => download('/api/backup')}>Download backup</button>
  <button onclick={restore}>Restore / merge backup</button>
</div>
<p class="hint">Backups exclude API keys. Restoring merges by last change; it never deletes newer local data.</p>

<style>
  .code {
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 4px;
    align-items: center;
  }
  .big {
    font-size: 1.9em;
    font-family: ui-monospace, monospace;
    letter-spacing: 0.08em;
    font-weight: 700;
    color: var(--accent);
  }
</style>
