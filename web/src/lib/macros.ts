export interface MacroEnv {
  user: string;
  char: string;
  group?: string;
  persona?: string;
  description?: string;
  personality?: string;
  scenario?: string;
  original?: string;
  lastMessage?: string;
  lastUserMessage?: string;
  lastCharMessage?: string;
  model?: string;
}

function pick<T>(arr: T[]): T {
  return arr[Math.floor(Math.random() * arr.length)];
}

function roll(spec: string): string {
  const m = spec.trim().match(/^(\d*)d(\d+)([+-]\d+)?$/i);
  if (!m) {
    const n = parseInt(spec, 10);
    return n > 0 ? String(1 + Math.floor(Math.random() * n)) : spec;
  }
  const count = Math.min(parseInt(m[1] || '1', 10), 100);
  const sides = parseInt(m[2], 10);
  let total = parseInt(m[3] || '0', 10);
  for (let i = 0; i < count; i++) total += 1 + Math.floor(Math.random() * sides);
  return String(total);
}

/** Expands SillyTavern-style macros such as {{char}}, {{user}}, {{random::a::b}} and {{roll:d20}}. */
export function substitute(text: string, env: MacroEnv): string {
  if (!text) return '';
  const now = new Date();
  const vars: Record<string, () => string> = {
    user: () => env.user,
    char: () => env.char,
    group: () => env.group ?? env.char,
    persona: () => env.persona ?? '',
    description: () => env.description ?? '',
    personality: () => env.personality ?? '',
    scenario: () => env.scenario ?? '',
    original: () => env.original ?? '',
    lastmessage: () => env.lastMessage ?? '',
    lastusermessage: () => env.lastUserMessage ?? '',
    lastcharmessage: () => env.lastCharMessage ?? '',
    model: () => env.model ?? '',
    time: () => now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
    date: () => now.toLocaleDateString(),
    weekday: () => now.toLocaleDateString([], { weekday: 'long' }),
    isotime: () => now.toTimeString().slice(0, 5),
    isodate: () => now.toISOString().slice(0, 10),
    newline: () => '\n',
    trim: () => '',
    noop: () => '',
  };
  let out = text.replace(/<USER>/gi, env.user).replace(/<BOT>/gi, env.char).replace(/<CHAR>/gi, env.char);
  out = out.replace(/\{\{\/\/[\s\S]*?\}\}/g, '');
  out = out.replace(/\{\{(random|pick)(::?)([\s\S]*?)\}\}/gi, (_, _k, sep, body: string) => {
    const items = sep === '::' ? body.split('::') : body.split(/(?<!\\),/).map((s) => s.replace(/\\,/g, ','));
    return pick(items.map((s) => s.trim()));
  });
  out = out.replace(/\{\{roll[: ]+([^}]+)\}\}/gi, (_, s) => roll(s));
  out = out.replace(/\{\{([a-zA-Z_]+)\}\}/g, (m, name: string) => {
    const f = vars[name.toLowerCase()];
    return f ? f() : m;
  });
  return out;
}
