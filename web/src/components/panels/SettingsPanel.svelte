<script lang="ts">
  import { api } from '../../lib/api';
  import { store } from '../../lib/store.svelte';

  let cur = $state('');
  let next = $state('');

  const save = () => store.saveSettings();

  async function changePassword() {
    try {
      await api.post('/auth/password', { current: cur, new: next });
      store.toast('Password changed. Sign in again.', 'ok');
      cur = next = '';
      setTimeout(() => location.reload(), 1200);
    } catch (e) {
      store.fail(e);
    }
  }

  async function logout() {
    await api.post('/auth/logout');
    location.reload();
  }
</script>

<h2>Settings</h2>

<h3>Appearance</h3>
<label class="field"><span>Theme</span>
  <select bind:value={store.settings.theme} onchange={save}>
    <option value="dark">Dark</option><option value="midnight">Midnight</option><option value="light">Light</option>
  </select>
</label>
<label class="field"><span>Accent color</span><input type="color" bind:value={store.settings.accent} oninput={save} /></label>
<label class="field"><span>Font scale ({store.settings.font_scale.toFixed(2)})</span>
  <input type="range" min="0.8" max="1.4" step="0.05" bind:value={store.settings.font_scale} oninput={save} /></label>
<label class="field"><span>Chat width ({store.settings.chat_width}px)</span>
  <input type="range" min="500" max="1600" step="20" bind:value={store.settings.chat_width} oninput={save} /></label>
<label class="field"><span>Avatars</span>
  <select bind:value={store.settings.avatar_style} onchange={save}>
    <option value="round">Round</option><option value="square">Square</option><option value="none">Hidden</option>
  </select>
</label>
<label class="check"><input type="checkbox" bind:checked={store.settings.show_reasoning} onchange={save} /> Show model reasoning</label>
<label class="check"><input type="checkbox" bind:checked={store.settings.show_usage} onchange={save} /> Show token usage under replies</label>
<label class="field"><span>Enter sends message</span>
  <select bind:value={store.settings.send_on_enter} onchange={save}>
    <option value="desktop">On desktop only</option><option value="always">Always</option><option value="never">Never (Ctrl+Enter or button)</option>
  </select>
</label>
<label class="field"><span>Custom CSS</span><textarea rows="5" bind:value={store.settings.custom_css} onchange={save}></textarea></label>

<h3>Account</h3>
{#if store.auth.required}
  <label class="field"><span>Current password</span><input type="password" bind:value={cur} autocomplete="current-password" /></label>
  <label class="field"><span>New password</span><input type="password" bind:value={next} autocomplete="new-password" /></label>
  <div class="row">
    <button onclick={changePassword} disabled={!next}>Change password</button>
    <span class="grow"></span>
    <button class="ghost" onclick={logout}>Sign out</button>
  </div>
{:else}
  <p class="muted small">Authentication is disabled on this instance.</p>
{/if}
