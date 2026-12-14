import type { Character, ChatData, ConnType, MsgData, Preset, Role, WIEntry } from './types';
import { substitute, type MacroEnv } from './macros';
import { scanWorldInfo } from './worldinfo';
import { estimateTokens } from './tokens';

export type GenType = 'normal' | 'continue' | 'impersonate';

export interface BuildInput {
  preset: Preset;
  connType: ConnType;
  model: string;
  char: Character;
  groupMembers?: Character[];
  persona: { name: string; description: string };
  history: MsgData[];
  chat: ChatData;
  entries: WIEntry[];
  wi: { depth: number; budget: number; recursive: boolean };
  type: GenType;
}

export interface ChatMessage {
  role: Role;
  content: string;
}

export interface BuiltPrompt {
  mode: 'chat' | 'text';
  messages: ChatMessage[];
  prompt: string;
  stop: string[];
  tokens: number;
  historyIncluded: number;
  historyTotal: number;
  activatedWI: WIEntry[];
}

export const msgText = (m: MsgData) => m.swipes[m.swipe_id] ?? '';

/** Minimal Handlebars: {{#if x}}...{{/if}} and {{x}}. */
export function renderTemplate(tpl: string, vars: Record<string, string>): string {
  let out = tpl.replace(/\{\{#if (\w+)\}\}([\s\S]*?)\{\{\/if\}\}/g, (_, k, body) => (vars[k]?.trim() ? body : ''));
  out = out.replace(/\{\{(\w+)\}\}/g, (m, k) => (k in vars ? vars[k] : m));
  return out;
}

interface Example {
  role: 'user' | 'assistant';
  text: string;
}

function parseExamples(raw: string, env: MacroEnv): Example[][] {
  if (!raw.trim()) return [];
  const text = substitute(raw, env);
  return text
    .split(/<START>/i)
    .map((block) => {
      const out: Example[] = [];
      for (const line of block.split('\n')) {
        const u = line.startsWith(env.user + ':');
        const c = line.startsWith(env.char + ':');
        if (u || c) {
          out.push({ role: u ? 'user' : 'assistant', text: line.slice((u ? env.user : env.char).length + 1).trim() });
        } else if (out.length && line.trim()) {
          out[out.length - 1].text += '\n' + line;
        } else if (line.trim()) {
          out.push({ role: 'assistant', text: line });
        }
      }
      return out;
    })
    .filter((b) => b.length);
}

interface Injection {
  depth: number;
  role: Role;
  content: string;
}

/** Inserts depth injections into a list, counting from the end. */
function inject<T>(list: T[], items: Injection[], make: (i: Injection) => T): T[] {
  const out = [...list];
  const sorted = [...items].filter((i) => i.content.trim()).sort((a, b) => b.depth - a.depth);
  for (const i of sorted) {
    const at = Math.max(0, out.length - Math.max(0, i.depth));
    out.splice(at, 0, make(i));
  }
  return out;
}

/**
 * Picks the first history index to include. Rounding the cut to `step`
 * messages keeps the prompt prefix identical for several turns, which keeps
 * provider-side prompt caching effective once the context is full.
 */
function trimHistory(costs: number[], budget: number, step: number): number {
  let used = 0;
  let start = costs.length;
  while (start > 0 && used + costs[start - 1] <= budget) {
    used += costs[start - 1];
    start--;
  }
  if (start === 0 || step <= 1) return start;
  return Math.min(costs.length - 1, Math.ceil(start / step) * step);
}

export function buildPrompt(input: BuildInput): BuiltPrompt {
  const { preset, char, persona, chat, type } = input;
  const isGroup = !!input.groupMembers?.length;
  const textMode = input.connType === 'openai-text';
  const history = input.history.filter((m) => !m.hidden);
  const lastOf = (role: MsgData['role']) => [...history].reverse().find((m) => m.role === role);
  const env: MacroEnv = {
    user: persona.name,
    char: char.name,
    group: isGroup ? input.groupMembers!.map((c) => c.name).join(', ') : char.name,
    persona: persona.description,
    description: char.description,
    personality: char.personality,
    scenario: char.scenario,
    model: input.model,
    lastMessage: history.length ? msgText(history[history.length - 1]) : '',
    lastUserMessage: lastOf('user') ? msgText(lastOf('user')!) : '',
    lastCharMessage: lastOf('char') ? msgText(lastOf('char')!) : '',
  };
  const sub = (s: string) => substitute(s ?? '', env);

  // World info
  const recent = history.slice(-Math.max(1, input.wi.depth)).map(msgText);
  const wi = scanWorldInfo(input.entries, recent, { budget: input.wi.budget, recursive: input.wi.recursive, subst: sub });

  let main = sub(preset.main_prompt);
  if (preset.prefer_char_prompt && char.system_prompt?.trim()) {
    main = substitute(char.system_prompt, { ...env, original: main });
  }
  let post = sub(preset.post_history_prompt);
  if (preset.prefer_char_post && char.post_history_instructions?.trim()) {
    post = substitute(char.post_history_instructions, { ...env, original: post });
  }

  const others = isGroup ? input.groupMembers!.filter((c) => c.name !== char.name) : [];
  const groupLine = others.length
    ? `This is a group chat. Characters present besides ${char.name}: ${others.map((c) => c.name).join(', ')}.`
    : '';

  // Injections that live near the end of the history.
  const injections: Injection[] = [...wi.depth];
  const an = [wi.anTop, sub(chat.author_note ?? ''), wi.anBottom].filter((s) => s.trim()).join('\n');
  if (an) injections.push({ depth: chat.an_depth ?? 4, role: chat.an_role ?? 'system', content: an });
  const dp = char.extensions?.depth_prompt;
  if (dp?.prompt?.trim()) {
    injections.push({ depth: Number(dp.depth ?? 4), role: (dp.role ?? 'system') as Role, content: sub(dp.prompt) });
  }

  const useNames = preset.names_in_messages === 'always' || (preset.names_in_messages === 'group' && isGroup);
  const examples = preset.example_mode === 'none' ? [] : parseExamples(char.mes_example ?? '', env);

  const reserve = preset.max_tokens + 32;
  const budgetTotal = Math.max(512, preset.context_size - reserve);

  const stop = [...(preset.stop ?? []).map(sub)];
  if (preset.stop_on_user_name && type !== 'impersonate') stop.push(`\n${persona.name}:`);

  if (!textMode) {
    const sys = [
      main,
      sub(preset.aux_prompt),
      wi.before,
      sub(char.description),
      char.personality?.trim() ? `${char.name}'s personality: ${sub(char.personality)}` : '',
      char.scenario?.trim() ? `Scenario: ${sub(char.scenario)}` : '',
      wi.after,
      persona.description?.trim() ? `${persona.name}'s persona: ${sub(persona.description)}` : '',
      groupLine,
      preset.example_mode === 'system' && examples.length
        ? '[Example dialogue, style reference only]\n' +
          examples
            .map((b) => b.map((e) => `${e.role === 'user' ? persona.name : char.name}: ${e.text}`).join('\n'))
            .join('\n\n')
        : '',
    ]
      .filter((s) => s && s.trim())
      .join('\n\n');

    const head: ChatMessage[] = [{ role: 'system', content: sys }];
    if (preset.example_mode === 'messages') {
      for (const block of examples) {
        for (const e of block) head.push({ role: e.role, content: e.text });
      }
    }
    const tail: ChatMessage[] = [];
    if (post.trim()) tail.push({ role: 'system', content: post });
    if (isGroup && type === 'normal' && preset.group_nudge.trim()) tail.push({ role: 'system', content: sub(preset.group_nudge) });
    if (type === 'impersonate') tail.push({ role: 'system', content: sub(preset.impersonate_prompt) });
    if (type === 'continue' && input.connType !== 'anthropic' && preset.continue_nudge.trim()) {
      tail.push({ role: 'system', content: sub(preset.continue_nudge) });
    }
    if (type === 'normal' && preset.prefill.trim()) tail.push({ role: 'assistant', content: sub(preset.prefill) });

    const toMsg = (m: MsgData): ChatMessage => {
      const role: Role = m.role === 'user' ? 'user' : m.role === 'system' ? 'system' : 'assistant';
      const text = msgText(m);
      return { role, content: useNames && m.role !== 'system' ? `${m.name}: ${text}` : text };
    };
    const hist = history.map(toMsg);
    // For Anthropic, a trailing assistant message on "continue" acts as a prefill.
    const fixed =
      [...head, ...tail].reduce((n, m) => n + estimateTokens(m.content) + 4, 0) +
      injections.reduce((n, i) => n + estimateTokens(i.content) + 4, 0);
    const costs = hist.map((m) => estimateTokens(m.content) + 4);
    const start = trimHistory(costs, budgetTotal - fixed, preset.trim_step);
    const kept = inject(hist.slice(start), injections, (i) => ({ role: i.role, content: i.content }));
    const messages = [...head, ...kept, ...tail];
    return {
      mode: 'chat',
      messages,
      prompt: '',
      stop,
      tokens: messages.reduce((n, m) => n + estimateTokens(m.content) + 4, 0),
      historyIncluded: hist.length - start,
      historyTotal: hist.length,
      activatedWI: wi.activated,
    };
  }

  // Text completion
  const ins = preset.instruct;
  const on = ins.enabled;
  const wrapSys = (s: string) => (on ? ins.system_prefix + s + ins.system_suffix : s + '\n');
  const story = renderTemplate(preset.story_string, {
    system: [main, sub(preset.aux_prompt)].filter((s) => s.trim()).join('\n'),
    wiBefore: wi.before,
    description: sub(char.description),
    personality: sub(char.personality),
    scenario: sub(char.scenario),
    wiAfter: wi.after,
    persona: persona.description ? sub(persona.description) : '',
    char: char.name,
    user: persona.name,
  });
  const fmt = (role: 'user' | 'char' | 'system', name: string, text: string, open = false) => {
    const label = (on ? ins.names || isGroup : true) && role !== 'system' ? `${name}: ` : '';
    if (!on) return role === 'system' ? text + '\n' : `${label}${text}${open ? '' : '\n'}`;
    if (role === 'system') return ins.system_prefix + text + ins.system_suffix;
    const [p, s] = role === 'user' ? [ins.input_prefix, ins.input_suffix] : [ins.output_prefix, ins.output_suffix];
    return p + label + text + (open ? '' : s);
  };
  let exampleText = '';
  if (examples.length && preset.example_mode !== 'none') {
    exampleText = examples
      .map((b) =>
        b.map((e) => fmt(e.role === 'user' ? 'user' : 'char', e.role === 'user' ? persona.name : char.name, e.text)).join(''),
      )
      .join(on ? '' : '***\n');
  }
  const head = wrapSys([story.trim(), groupLine].filter(Boolean).join('\n')) + exampleText;
  const lines = history.map((m, i) => {
    const open = type === 'continue' && i === history.length - 1;
    return fmt(m.role, m.name, msgText(m), open);
  });
  let tailText = '';
  if (type !== 'continue') {
    if (post.trim()) tailText += fmt('system', '', post);
    if (type === 'impersonate') {
      tailText += on ? ins.input_prefix + (ins.names ? `${persona.name}:` : '') : `${persona.name}:`;
    } else {
      tailText += on ? ins.output_prefix + (ins.names || isGroup ? `${char.name}:` : '') : `${char.name}:`;
      if (preset.prefill.trim()) tailText += ' ' + sub(preset.prefill);
    }
  }
  const fixed = estimateTokens(head + tailText) + injections.reduce((n, i) => n + estimateTokens(i.content), 0);
  const costs = lines.map(estimateTokens);
  const start = trimHistory(costs, budgetTotal - fixed, preset.trim_step);
  const kept = inject(lines.slice(start), injections, (i) => fmt('system', '', i.content));
  const prompt = head + kept.join('') + tailText;
  if (on) {
    stop.push(...ins.stop);
    if (ins.input_prefix.trim()) stop.push(ins.input_prefix.trim());
  }
  return {
    mode: 'text',
    messages: [],
    prompt,
    stop: [...new Set(stop.filter((s) => s))],
    tokens: estimateTokens(prompt),
    historyIncluded: lines.length - start,
    historyTotal: lines.length,
    activatedWI: wi.activated,
  };
}

/** Cuts a reply back to its last complete sentence. */
export function trimIncomplete(text: string): string {
  const m = text.match(/^[\s\S]*[.!?…。！？](?:["”’*)\]_~]+)?/);
  if (!m) return text;
  let cut = m[0];
  if (cut.length < text.length * 0.5) return text;
  // Close a dangling quote or action span left open by the cut.
  if ((cut.match(/"/g)?.length ?? 0) % 2 === 1) cut += '"';
  if ((cut.match(/(?<!\*)\*(?!\*)/g)?.length ?? 0) % 2 === 1) cut += '*';
  return cut;
}

/** Removes an echoed "Name:" prefix and stops at local stop strings. */
export function cleanOutput(text: string, opts: { name: string; stop: string[] }): { text: string; stopped: boolean } {
  let out = text;
  let stopped = false;
  for (const s of opts.stop) {
    if (!s) continue;
    const i = out.indexOf(s);
    if (i >= 0) {
      out = out.slice(0, i);
      stopped = true;
    }
  }
  const prefix = opts.name + ':';
  if (out.trimStart().startsWith(prefix)) out = out.trimStart().slice(prefix.length);
  return { text: out, stopped };
}
