<script lang="ts">
  import { api } from '../lib/api';
  import { store } from '../lib/store.svelte';

  let password = $state('');
  let code = $state('');
  let error = $state('');
  let busy = $state(false);
  let useCode = $state(false);

  // Links like https://host/#sync=ABCDE-FGHJK prefill the code.
  const m = location.hash.match(/sync=([\w-]+)/);
  if (m) {
    useCode = true;
    code = m[1];
    history.replaceState(null, '', location.pathname);
  }

  async function submit(e: Event) {
    e.preventDefault();
    busy = true;
    error = '';
    try {
      if (useCode) await api.post('/sync/link', { code });
      else await api.post('/auth/login', { password });
      await store.checkAuth();
    } catch (err) {
      error = (err as Error).message === 'unauthorized' ? (useCode ? 'Invalid or expired code' : 'Wrong password') : (err as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <form class="card" onsubmit={submit}>
    <h1>SillyTavern Next</h1>
    {#if store.auth.setup && !useCode}
      <p class="muted">First run: choose a password for this instance.</p>
    {/if}
    {#if useCode}
      <label class="field">
        <span>Sync code from a signed-in device</span>
        <input type="text" bind:value={code} placeholder="ABCDE-FGHJK" autocomplete="off" autocapitalize="characters" />
      </label>
    {:else}
      <label class="field">
        <span>{store.auth.setup ? 'New password' : 'Password'}</span>
        <input type="password" bind:value={password} autocomplete={store.auth.setup ? 'new-password' : 'current-password'} />
      </label>
    {/if}
    {#if error}<p class="err">{error}</p>{/if}
    <button class="primary" disabled={busy}>{useCode ? 'Link this device' : store.auth.setup ? 'Set password' : 'Sign in'}</button>
    <button type="button" class="ghost" onclick={() => (useCode = !useCode)}>
      {useCode ? 'Use password instead' : 'Use a sync code instead'}
    </button>
  </form>
</div>

<style>
  .wrap {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  form {
    width: min(380px, 100%);
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 24px;
  }
  h1 {
    font-size: 1.4em;
    margin: 0 0 10px;
  }
</style>
