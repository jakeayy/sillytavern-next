import { api, uid, setUnauthorizedHandler } from './api';
import type {
  Character,
  ChatData,
  Connection,
  Doc,
  Group,
  Msg,
  MsgData,
  Persona,
  Preset,
  Settings,
  SwipeInfo,
  Usage,
  World,
  WIEntry,
} from './types';
import { defaultPreset, defaultSettings } from './defaults';
import { buildPrompt, cleanOutput, msgText, trimIncomplete, type BuiltPrompt, type GenType } from './prompt';
import { substitute } from './macros';
import { importEntries, normalizeWorld } from './worldinfo';

export type Panel =
  | 'connection'
  | 'preset'
  | 'worlds'
  | 'personas'
  | 'settings'
  | 'chub'
  | 'characters'
  | 'chats'
  | 'charedit'
  | 'groupedit'
  | 'sync'
  | null;

interface Toast {
  id: number;
  text: string;
  kind: 'info' | 'error' | 'ok';
}

type CharSummary = Pick<Character, 'name' | 'tags' | 'fav' | 'avatar' | 'creator' | 'creator_notes' | 'chub' | 'last_chat_at'>;

function debounce(fn: () => void, ms: number) {
  let t: ReturnType<typeof setTimeout> | undefined;
  return () => {
    clearTimeout(t);
    t = setTimeout(fn, ms);
  };
}


class Store {
  ready = $state(false);
  auth = $state({ checked: false, required: true, authed: false, setup: false });

  settings = $state<Settings>(defaultSettings());
  characters = $state<Doc<CharSummary>[]>([]);
  personas = $state<Doc<Persona>[]>([]);
  worlds = $state<Doc<World>[]>([]);
  presets = $state<Doc<Preset>[]>([]);
  connections = $state<Doc<Connection>[]>([]);
  groups = $state<Doc<Group>[]>([]);

  char = $state<Doc<Character> | null>(null);
  group = $state<Doc<Group> | null>(null);
  groupChars = $state<Doc<Character>[]>([]);
  chat = $state<Doc<ChatData> | null>(null);
  messages = $state<Msg[]>([]);

  generating = $state(false);
  streamingId = $state<string | null>(null);
  streamReasoning = $state('');
  lastPrompt = $state<BuiltPrompt | null>(null);
  impersonated = $state<string | null>(null);

  panel = $state<Panel>(null);
  editingCharId = $state<string | null>(null);
  editingGroupId = $state<string | null>(null);
  toasts = $state<Toast[]>([]);

  private abort: AbortController | null = null;
  private toastSeq = 0;

  preset = $derived(
    this.presets.find((p) => p.id === this.settings.active_preset)?.data ?? this.presets[0]?.data ?? defaultPreset(),
  );
  connection = $derived(
    this.connections.find((c) => c.id === this.settings.active_connection) ?? this.connections[0] ?? null,
  );
  persona = $derived.by(() => {
    const id = this.chat?.data.persona_id || this.settings.active_persona;
    const p = this.personas.find((x) => x.id === id);
    return p ? p : null;
  });
  userName = $derived(this.persona?.data.name || this.settings.user_name || 'User');

  toast(text: string, kind: Toast['kind'] = 'info') {
    const id = ++this.toastSeq;
    this.toasts.push({ id, text, kind });
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), kind === 'error' ? 7000 : 3500);
  }

  fail(e: unknown) {
    this.toast(e instanceof Error ? e.message : String(e), 'error');
  }

  async checkAuth() {
    setUnauthorizedHandler(() => {
      this.auth.authed = false;
      this.ready = false;
    });
    const s = await api.get<any>('/auth/status');
    this.auth = { checked: true, required: s.auth_required, authed: s.authenticated, setup: s.setup_needed };
    if (s.authenticated) await this.loadAll();
  }

  async loadAll() {
    const [chars, personas, worlds, presets, conns, groups, settings] = await Promise.all([
      api.list<CharSummary>('character'),
      api.list<Persona>('persona'),
      api.list<World>('world'),
      api.list<Preset>('preset'),
      api.list<Connection>('connection'),
      api.list<Group>('group'),
      api.list<Settings>('settings'),
    ]);
    this.characters = chars;
    this.personas = personas;
    this.worlds = worlds.map((w) => ({ ...w, data: normalizeWorld(w.data) }));
    this.connections = conns;
    this.groups = groups;
    const main = settings.find((s) => s.id === 'main');
    this.settings = { ...defaultSettings(), ...(main?.data ?? {}) };
    if (presets.length === 0) {
      const p = defaultPreset();
      const r = await api.create('preset', p);
      presets.push({ id: r.id, updated_at: r.updated_at, data: p });
      this.settings.active_preset = r.id;
    }
    // Fill fields added in newer versions.
    this.presets = presets.map((p) => ({ ...p, data: { ...defaultPreset(p.data.name), ...p.data } }));
    this.ready = true;
    this.applyTheme();
    const last = localStorage.getItem('stn_last');
    if (last) {
      const [kind, id, chatId] = last.split(':');
      try {
        if (kind === 'c' && this.characters.some((c) => c.id === id)) await this.openCharacter(id, chatId);
        if (kind === 'g' && this.groups.some((g) => g.id === id)) await this.openGroup(id, chatId);
      } catch {}
    }
  }

  private persistSettings = debounce(() => {
    api.save('settings', 'main', $state.snapshot(this.settings)).catch((e) => this.fail(e));
  }, 600);

  saveSettings() {
    this.applyTheme();
    this.persistSettings();
  }

  applyTheme() {
    const root = document.documentElement;
    root.dataset.theme = this.settings.theme;
    root.dataset.avatars = this.settings.avatar_style;
    root.style.setProperty('--accent', this.settings.accent);
    root.style.setProperty('--font-scale', String(this.settings.font_scale));
    root.style.setProperty('--chat-width', this.settings.chat_width + 'px');
    let el = document.getElementById('custom-css');
    if (!el) {
      el = document.createElement('style');
      el.id = 'custom-css';
      document.head.appendChild(el);
    }
    el.textContent = this.settings.custom_css;
  }

  openPanel(p: Panel) {
    this.panel = this.panel === p ? null : p;
  }

  // ---------- Docs ----------

  async savePreset(id: string, data: Preset) {
    await api.save('preset', id, data);
    const i = this.presets.findIndex((p) => p.id === id);
    if (i >= 0) this.presets[i] = { ...this.presets[i], data };
  }

  async refreshCharacters() {
    this.characters = await api.list<CharSummary>('character');
  }

  async refreshWorlds() {
    this.worlds = (await api.list<World>('world')).map((w) => ({ ...w, data: normalizeWorld(w.data) }));
  }

  async saveCharacter(id: string, data: Character) {
    await api.save('character', id, data);
    if (this.char?.id === id) this.char = { ...this.char, data };
    const gi = this.groupChars.findIndex((c) => c.id === id);
    if (gi >= 0) this.groupChars[gi] = { ...this.groupChars[gi], data };
    await this.refreshCharacters();
  }

  async deleteCharacter(id: string) {
    await api.remove('character', id);
    if (this.char?.id === id) this.closeChat();
    await this.refreshCharacters();
  }

  closeChat() {
    this.char = null;
    this.group = null;
    this.groupChars = [];
    this.chat = null;
    this.messages = [];
    localStorage.removeItem('stn_last');
  }

  // ---------- Chats ----------

  private remember() {
    if (!this.chat) return;
    const key = this.group ? `g:${this.group.id}:${this.chat.id}` : `c:${this.char?.id}:${this.chat.id}`;
    localStorage.setItem('stn_last', key);
  }

  async openCharacter(id: string, chatId?: string) {
    this.stop();
    const doc = await api.doc<Character>('character', id);
    this.char = doc;
    this.group = null;
    this.groupChars = [];
    const chats = await api.chats({ character_id: id });
    const target = chats.find((c) => c.id === chatId) ?? chats[0];
    if (target) await this.loadChat(target);
    else await this.newChat();
    this.panel = null;
  }

  async openGroup(id: string, chatId?: string) {
    this.stop();
    const g = await api.doc<Group>('group', id);
    this.group = g;
    this.groupChars = (await Promise.all(g.data.members.map((m) => api.doc<Character>('character', m).catch(() => null)))).filter(
      (x): x is Doc<Character> => !!x,
    );
    this.char = this.groupChars[0] ?? null;
    const chats = await api.chats({ group_id: id });
    const target = chats.find((c) => c.id === chatId) ?? chats[0];
    if (target) await this.loadChat(target);
    else await this.newChat();
    this.panel = null;
  }

  async loadChat(chat: Doc<ChatData>) {
    this.stop();
    this.chat = { id: chat.id, updated_at: chat.updated_at, data: chat.data };
    this.messages = await api.messages(chat.id);
    this.remember();
  }

  async saveChatMeta() {
    if (!this.chat) return;
    await api.save('chat', this.chat.id, $state.snapshot(this.chat.data));
  }

  private greeting(c: Doc<Character>): MsgData | null {
    const greetings = [c.data.first_mes, ...(c.data.alternate_greetings ?? [])].filter((g) => g?.trim());
    if (!greetings.length) return null;
    const env = { user: this.userName, char: c.data.name, persona: this.persona?.data.description ?? '' };
    return {
      role: 'char',
      name: c.data.name,
      char_id: c.id,
      swipes: greetings.map((g) => substitute(g, env)),
      swipe_id: 0,
      created: Date.now(),
    };
  }

  async newChat() {
    const now = Date.now();
    const data: ChatData = {
      title: new Date(now).toLocaleString(),
      created_at: now,
      ...(this.group ? { group_id: this.group.id } : { character_id: this.char!.id }),
    };
    const r = await api.create('chat', data);
    this.chat = { id: r.id, updated_at: r.updated_at, data };
    this.messages = [];
    const speakers = this.group ? this.groupChars.filter((c) => !this.group!.data.disabled.includes(c.id)) : [this.char!];
    for (const c of speakers) {
      const g = this.greeting(c);
      if (g) await this.addMessage(g);
    }
    this.remember();
  }

  async deleteChat(id: string) {
    await api.remove('chat', id);
    if (this.chat?.id === id) {
      if (this.group) await this.openGroup(this.group.id);
      else if (this.char) await this.openCharacter(this.char.id);
    }
  }

  private nextSeq() {
    return (this.messages.at(-1)?.seq ?? 0) + 1;
  }

  async addMessage(data: MsgData): Promise<Msg> {
    const m: Msg = { id: uid(), seq: this.nextSeq(), data };
    this.messages.push(m);
    await this.persist(m);
    return this.messages[this.messages.length - 1];
  }

  async persist(m: Msg) {
    if (!this.chat) return;
    await api.putMessage(this.chat.id, $state.snapshot(m) as Msg);
  }

  async deleteMessage(id: string) {
    if (!this.chat) return;
    this.messages = this.messages.filter((m) => m.id !== id);
    await api.delMessage(this.chat.id, id);
  }

  async deleteFrom(id: string) {
    if (!this.chat) return;
    const i = this.messages.findIndex((m) => m.id === id);
    if (i < 0) return;
    this.messages = this.messages.slice(0, i);
    await api.replaceMessages(this.chat.id, $state.snapshot(this.messages) as Msg[]);
  }

  async editMessage(id: string, text: string) {
    const m = this.messages.find((x) => x.id === id);
    if (!m) return;
    m.data.swipes[m.data.swipe_id] = text;
    await this.persist(m);
  }

  /** Copies messages up to and including `id` into a new chat. */
  async branch(id: string) {
    if (!this.chat) return;
    const i = this.messages.findIndex((m) => m.id === id);
    const data: ChatData = {
      ...$state.snapshot(this.chat.data),
      title: `Branch of ${this.chat.data.title}`,
      created_at: Date.now(),
    };
    const r = await api.create('chat', data);
    const msgs = $state.snapshot(this.messages.slice(0, i + 1)).map((m) => ({ ...m, id: uid() })) as Msg[];
    await api.replaceMessages(r.id, msgs);
    this.chat = { id: r.id, updated_at: r.updated_at, data };
    this.messages = msgs;
    this.remember();
    this.toast('Branch created', 'ok');
  }

  async swipe(id: string, dir: -1 | 1) {
    const m = this.messages.find((x) => x.id === id);
    if (!m || this.generating) return;
    const next = m.data.swipe_id + dir;
    if (next < 0) return;
    const isLast = this.messages.at(-1)?.id === id;
    if (next >= m.data.swipes.length) {
      if (isLast && m.data.role === 'char') await this.generate('normal', { swipe: true });
      return;
    }
    m.data.swipe_id = next;
    await this.persist(m);
  }

  // ---------- Generation ----------

  stop() {
    this.abort?.abort();
    this.abort = null;
  }

  async send(text: string) {
    if (this.generating || !this.chat) return;
    if (text.trim()) {
      await this.addMessage({
        role: 'user',
        name: this.userName,
        swipes: [text],
        swipe_id: 0,
        created: Date.now(),
      });
    }
    if (this.group) await this.runGroupTurn(text);
    else await this.generate('normal');
  }

  private pickSpeakers(text: string): Doc<Character>[] {
    const g = this.group!.data;
    const active = this.groupChars.filter((c) => !g.disabled.includes(c.id));
    if (!active.length) return [];
    if (g.strategy === 'list') return active;
    if (g.strategy === 'manual') return [];
    const lower = text.toLowerCase();
    const mentioned = active.filter((c) => lower.includes(c.data.name.toLowerCase()));
    if (mentioned.length) return mentioned;
    const lastSpeaker = [...this.messages].reverse().find((m) => m.data.role === 'char')?.data.char_id;
    const pool = active.length > 1 ? active.filter((c) => c.id !== lastSpeaker) : active;
    const weights = pool.map((c) => Number(c.data.extensions?.talkativeness ?? 0.5) + 0.05);
    let r = Math.random() * weights.reduce((a, b) => a + b, 0);
    for (let i = 0; i < pool.length; i++) {
      r -= weights[i];
      if (r <= 0) return [pool[i]];
    }
    return [pool[0]];
  }

  async runGroupTurn(text: string) {
    for (const c of this.pickSpeakers(text)) {
      const ok = await this.generate('normal', { speaker: c });
      if (!ok) break;
    }
  }

  private entriesFor(speaker: Doc<Character>): WIEntry[] {
    const ids = new Set([
      ...(this.settings.active_worlds ?? []),
      ...(speaker.data.world_ids ?? []),
      ...(this.chat?.data.world_ids ?? []),
    ]);
    const entries = this.worlds.filter((w) => ids.has(w.id)).flatMap((w) => w.data.entries);
    if (speaker.data.character_book) entries.push(...importEntries(speaker.data.character_book));
    return entries;
  }

  previewPrompt(): BuiltPrompt | null {
    const speaker = this.char;
    if (!speaker || !this.chat) return null;
    return this.build(speaker, this.messages.map((m) => m.data), 'normal');
  }

  private build(speaker: Doc<Character>, history: MsgData[], type: GenType): BuiltPrompt {
    const conn = this.connection!;
    return buildPrompt({
      preset: this.preset,
      connType: conn?.data.type ?? 'openai',
      model: conn?.data.model ?? '',
      char: speaker.data,
      groupMembers: this.group ? this.groupChars.map((c) => c.data) : undefined,
      persona: { name: this.userName, description: this.persona?.data.description ?? '' },
      history,
      chat: this.chat!.data,
      entries: this.entriesFor(speaker),
      wi: { depth: this.settings.wi_scan_depth, budget: this.settings.wi_budget, recursive: this.settings.wi_recursive },
      type,
    });
  }

  /**
   * Runs one generation. Returns false when stopped or failed.
   * `swipe` regenerates the last character message as a new swipe.
   */
  async generate(type: GenType, opts: { swipe?: boolean; speaker?: Doc<Character> } = {}): Promise<boolean> {
    if (this.generating || !this.chat) return false;
    const conn = this.connection;
    if (!conn) {
      this.toast('Set up an API connection first', 'error');
      this.panel = 'connection';
      return false;
    }
    const last = this.messages.at(-1);
    let speaker = opts.speaker ?? this.char;
    if ((opts.swipe || type === 'continue') && last?.data.char_id) {
      speaker = this.groupChars.find((c) => c.id === last.data.char_id) ?? speaker;
    }
    if (!speaker) return false;
    if (type === 'continue' && (!last || last.data.role !== 'char')) {
      // Nothing to continue: generate a fresh reply.
      type = 'normal';
    }

    this.generating = true;
    this.streamReasoning = '';
    const preset = this.preset;
    const started = Date.now();
    let target: Msg | null = null;
    let base = '';
    let history = this.messages.map((m) => m.data);

    if (type === 'impersonate') {
      // Output goes to the input box.
    } else if (opts.swipe && last && last.data.role === 'char') {
      history = history.slice(0, -1);
      last.data.swipes.push('');
      last.data.swipe_info = last.data.swipe_info ?? [];
      last.data.swipe_id = last.data.swipes.length - 1;
      target = last;
    } else if (type === 'continue' && last) {
      target = last;
      base = msgText(last.data);
    } else {
      const m: Msg = {
        id: uid(),
        seq: this.nextSeq(),
        data: { role: 'char', name: speaker.data.name, char_id: speaker.id, swipes: [''], swipe_id: 0, created: Date.now(), swipe_info: [] },
      };
      this.messages.push(m);
      target = this.messages[this.messages.length - 1];
    }
    if (target) this.streamingId = target.id;

    const info: SwipeInfo = { model: conn.data.model };
    const usage: Usage = {};
    let text = base;
    let reasoning = '';
    let ok = true;
    let rounds = 0;
    let genType: GenType = type;

    try {
      while (true) {
        const built = this.build(speaker, history, genType);
        this.lastPrompt = built;
        const r = await this.stream(conn.id, built, preset, (delta, kind) => {
          if (kind === 'r') {
            reasoning += delta;
            this.streamReasoning = reasoning;
          }
          if (target && kind === 'd') {
            target.data.swipes[target.data.swipe_id] = this.join(text, delta, built.mode);
          }
          if (type === 'impersonate' && kind === 'd') this.impersonated = delta;
        }, speaker.data.name);
        for (const k of Object.keys(r.usage) as (keyof Usage)[]) {
          usage[k] = (usage[k] ?? 0) + (r.usage[k] ?? 0);
        }
        info.finish = r.finish;
        if (type === 'impersonate') {
          this.impersonated = r.text.trim();
          break;
        }
        text = this.join(text, r.text, built.mode);
        const truncated = r.finish === 'length';
        if (truncated && !r.aborted && rounds < preset.auto_continue && target) {
          rounds++;
          target.data.swipes[target.data.swipe_id] = text;
          history = [...history.filter((h) => h !== target!.data), $state.snapshot(target.data) as MsgData];
          genType = 'continue';
          continue;
        }
        if (truncated && preset.trim_incomplete) text = trimIncomplete(text);
        ok = !r.aborted;
        break;
      }
    } catch (e) {
      ok = false;
      if ((e as Error).name !== 'AbortError') this.fail(e);
    } finally {
      if (target) {
        const final = text.trim() ? text.replace(/^\s+/, '').replace(/\s+$/, '') : '';
        if (!final && !base) {
          // Nothing generated: drop the empty swipe or message.
          if (opts.swipe) {
            target.data.swipes.pop();
            target.data.swipe_id = target.data.swipes.length - 1;
          } else if (type !== 'continue') {
            this.messages = this.messages.filter((m) => m.id !== target!.id);
            target = null;
          }
        } else {
          target.data.swipes[target.data.swipe_id] = final;
          info.reasoning = reasoning || undefined;
          info.usage = usage;
          info.gen_ms = Date.now() - started;
          const infos = target.data.swipe_info ?? [];
          const prev = infos[target.data.swipe_id];
          if (type === 'continue' && prev?.usage) {
            for (const k of Object.keys(prev.usage) as (keyof Usage)[]) usage[k] = (usage[k] ?? 0) + (prev.usage[k] ?? 0);
            if (prev.reasoning) info.reasoning = prev.reasoning + (reasoning ? '\n\n' + reasoning : '');
          }
          infos[target.data.swipe_id] = { ...(prev ?? {}), ...info };
          target.data.swipe_info = infos;
        }
        if (target) await this.persist(target).catch((e) => this.fail(e));
      }
      this.generating = false;
      this.streamingId = null;
      this.streamReasoning = '';
      this.abort = null;
    }
    return ok;
  }

  /** Joins a continuation onto existing text. */
  private join(base: string, add: string, mode: 'chat' | 'text'): string {
    if (!base) return add;
    if (mode === 'text' || /\s$/.test(base) || /^[\s.,!?;:)\]…'’-]/.test(add)) return base + add;
    return base + ' ' + add;
  }

  private async stream(
    connectionId: string,
    built: BuiltPrompt,
    preset: Preset,
    /** Receives reasoning deltas (`r`) or the full visible text so far (`d`). */
    onDelta: (d: string, kind: 'd' | 'r') => void,
    charName: string,
  ): Promise<{ text: string; finish?: string; usage: Usage; aborted: boolean }> {
    let extra: Record<string, any> | undefined;
    if (preset.extra_json?.trim()) {
      try {
        extra = JSON.parse(preset.extra_json);
      } catch {
        throw new Error('Preset "extra JSON" is not valid JSON');
      }
    }
    const params = {
      max_tokens: preset.max_tokens,
      temperature: preset.temperature,
      top_p: preset.top_p,
      top_k: preset.top_k,
      min_p: preset.min_p,
      frequency_penalty: preset.frequency_penalty,
      presence_penalty: preset.presence_penalty,
      repetition_penalty: preset.repetition_penalty,
      seed: preset.seed,
      reasoning_effort: preset.reasoning_effort || null,
      thinking_budget: preset.thinking_budget,
      stop: built.stop,
      extra,
    };
    this.abort = new AbortController();
    const res = await fetch('/api/generate', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        connection_id: connectionId,
        messages: built.mode === 'chat' ? built.messages : undefined,
        prompt: built.mode === 'text' ? built.prompt : undefined,
        params,
        stream: preset.stream,
      }),
      signal: this.abort.signal,
    });
    if (!res.ok) {
      let msg = res.statusText;
      try {
        msg = (await res.json()).error ?? msg;
      } catch {}
      throw new Error(msg);
    }
    const usage: Usage = {};
    if (!preset.stream) {
      const j = await res.json();
      const c = cleanOutput(j.text ?? '', { name: charName, stop: built.stop });
      if (j.reasoning) onDelta(j.reasoning, 'r');
      onDelta(c.text, 'd');
      return { text: c.text, finish: c.stopped ? 'stop' : j.finish_reason, usage: j.usage ?? {}, aborted: false };
    }
    const reader = res.body!.getReader();
    const dec = new TextDecoder();
    let buf = '';
    let raw = '';
    let finish: string | undefined;
    let aborted = false;
    let shown = '';
    try {
      outer: while (true) {
        const { value, done } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        let idx;
        while ((idx = buf.indexOf('\n\n')) >= 0) {
          const block = buf.slice(0, idx);
          buf = buf.slice(idx + 2);
          for (const line of block.split('\n')) {
            if (!line.startsWith('data:')) continue;
            const ev = JSON.parse(line.slice(5));
            if (ev.e) throw new Error(typeof ev.e === 'string' ? ev.e : JSON.stringify(ev.e));
            if (ev.r) onDelta(ev.r, 'r');
            if (ev.u) for (const [k, v] of Object.entries(ev.u)) if (typeof v === 'number') (usage as any)[k] = v;
            if (ev.f) finish = ev.f;
            if (ev.d) {
              raw += ev.d;
              const c = cleanOutput(raw, { name: charName, stop: built.stop });
              if (c.text !== shown) onDelta(c.text, 'd');
              shown = c.text;
              if (c.stopped) {
                // Stop string hit locally: cancel upstream to save tokens.
                finish = 'stop';
                this.abort?.abort();
                break outer;
              }
            }
          }
        }
      }
    } catch (e) {
      if ((e as Error).name === 'AbortError') aborted = finish !== 'stop';
      else throw e;
    }
    return { text: shown, finish, usage, aborted };
  }
}

export const store = new Store();
