import type { WIEntry, World, WIPosition } from './types';
import { emptyEntry } from './defaults';
import { estimateTokens } from './tokens';

const ST_POSITIONS: WIPosition[] = ['before', 'after', 'an_top', 'an_bottom', 'depth', 'before', 'after'];
const ST_LOGIC: WIEntry['logic'][] = ['and_any', 'not_all', 'not_any', 'and_all'];
const ROLES = ['system', 'user', 'assistant'] as const;

const arr = (v: unknown): string[] =>
  Array.isArray(v) ? v.map(String).filter(Boolean) : typeof v === 'string' && v ? v.split(',').map((s) => s.trim()) : [];

/** Converts SillyTavern world files and V2 character_book entries into internal entries. */
export function importEntries(book: any): WIEntry[] {
  if (!book) return [];
  const raw: any[] = Array.isArray(book.entries) ? book.entries : Object.values(book.entries ?? {});
  return raw.map((e: any, i: number) => {
    const ext = e.extensions ?? {};
    let position: WIPosition = 'before';
    if (typeof e.position === 'number') position = ST_POSITIONS[e.position] ?? 'before';
    else if (e.position === 'after_char') position = 'after';
    if (typeof ext.position === 'number') position = ST_POSITIONS[ext.position] ?? position;
    const logicIdx = e.selectiveLogic ?? ext.selectiveLogic ?? 0;
    return {
      ...emptyEntry(),
      comment: e.comment ?? e.name ?? '',
      keys: arr(e.key ?? e.keys),
      secondary: arr(e.keysecondary ?? e.secondary_keys),
      logic: ST_LOGIC[logicIdx] ?? 'and_any',
      content: e.content ?? '',
      constant: !!e.constant,
      enabled: e.disable !== undefined ? !e.disable : e.enabled !== false,
      order: Number(e.order ?? e.insertion_order ?? 100),
      position,
      depth: Number(e.depth ?? ext.depth ?? 4),
      role: ROLES[Number(e.role ?? ext.role ?? 0)] ?? 'system',
      case_sensitive: !!(e.caseSensitive ?? e.case_sensitive ?? ext.case_sensitive),
      whole_words: (e.matchWholeWords ?? ext.match_whole_words) !== false,
      probability: e.useProbability === false ? 100 : Number(e.probability ?? ext.probability ?? 100),
      id: String(e.uid ?? e.id ?? i) + '_' + Math.random().toString(36).slice(2, 7),
    };
  });
}

/** Exports entries in SillyTavern's world file format. */
export function exportWorld(w: World) {
  const entries: Record<string, any> = {};
  w.entries.forEach((e, i) => {
    entries[i] = {
      uid: i,
      key: e.keys,
      keysecondary: e.secondary,
      comment: e.comment,
      content: e.content,
      constant: e.constant,
      selective: e.secondary.length > 0,
      selectiveLogic: ST_LOGIC.indexOf(e.logic),
      order: e.order,
      position: Math.max(0, ST_POSITIONS.indexOf(e.position)),
      disable: !e.enabled,
      depth: e.depth,
      role: ROLES.indexOf(e.role as any),
      probability: e.probability,
      useProbability: e.probability < 100,
      caseSensitive: e.case_sensitive,
      matchWholeWords: e.whole_words,
    };
  });
  return { name: w.name, entries };
}

/** Ensures a world doc has internal entries (chub imports store the raw book). */
export function normalizeWorld(w: World): World {
  if ((!w.entries || w.entries.length === 0) && w.book) {
    return { name: w.name, description: w.book.description ?? '', entries: importEntries(w.book) };
  }
  return { ...w, entries: w.entries ?? [] };
}

function escapeRe(s: string) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function matches(key: string, text: string, e: WIEntry): boolean {
  const k = key.trim();
  if (!k) return false;
  const re = k.match(/^\/(.+)\/([gimsuy]*)$/);
  if (re) {
    try {
      return new RegExp(re[1], re[2]).test(text);
    } catch {
      return false;
    }
  }
  const flags = e.case_sensitive ? '' : 'i';
  if (e.whole_words && /^[\p{L}\p{N}_ ]+$/u.test(k)) {
    return new RegExp(`(?:^|[^\\p{L}\\p{N}_])${escapeRe(k)}(?:$|[^\\p{L}\\p{N}_])`, flags + 'u').test(text);
  }
  return e.case_sensitive ? text.includes(k) : text.toLowerCase().includes(k.toLowerCase());
}

function activated(e: WIEntry, text: string): boolean {
  if (!e.keys.some((k) => matches(k, text, e))) return false;
  if (e.secondary.length === 0) return true;
  const hits = e.secondary.map((k) => matches(k, text, e));
  switch (e.logic) {
    case 'and_all':
      return hits.every(Boolean);
    case 'not_any':
      return !hits.some(Boolean);
    case 'not_all':
      return !hits.every(Boolean);
    default:
      return hits.some(Boolean);
  }
}

export interface WIResult {
  before: string;
  after: string;
  anTop: string;
  anBottom: string;
  depth: { depth: number; role: WIEntry['role']; content: string }[];
  activated: WIEntry[];
}

/** Scans recent chat text and returns activated entries grouped by position. */
export function scanWorldInfo(
  entries: WIEntry[],
  recent: string[],
  opts: { budget: number; recursive: boolean; subst: (s: string) => string },
): WIResult {
  const pool = entries.filter((e) => e.enabled && e.content.trim());
  const chosen = new Set<WIEntry>();
  let buffer = recent.join('\n');
  for (let pass = 0; pass < (opts.recursive ? 3 : 1); pass++) {
    const fresh = pool.filter((e) => !chosen.has(e) && (e.constant || activated(e, buffer)));
    if (fresh.length === 0) break;
    for (const e of fresh) {
      if (e.probability < 100 && Math.random() * 100 >= e.probability) continue;
      chosen.add(e);
    }
    buffer += '\n' + fresh.map((e) => e.content).join('\n');
  }
  // Highest order wins the budget; constants first.
  const sorted = [...chosen].sort((a, b) => Number(b.constant) - Number(a.constant) || b.order - a.order);
  const kept: WIEntry[] = [];
  let used = 0;
  for (const e of sorted) {
    const t = estimateTokens(e.content);
    if (used + t > opts.budget) continue;
    used += t;
    kept.push(e);
  }
  kept.sort((a, b) => a.order - b.order);
  const join = (pos: WIPosition) =>
    kept
      .filter((e) => e.position === pos)
      .map((e) => opts.subst(e.content))
      .join('\n');
  return {
    before: join('before'),
    after: join('after'),
    anTop: join('an_top'),
    anBottom: join('an_bottom'),
    depth: kept
      .filter((e) => e.position === 'depth')
      .map((e) => ({ depth: e.depth, role: e.role, content: opts.subst(e.content) })),
    activated: kept,
  };
}
