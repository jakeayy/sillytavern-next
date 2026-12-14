import { api, downloadText, pickFile, uid } from './api';
import { store } from './store.svelte';
import type { ChatData, Msg } from './types';

/** Exports the open chat in SillyTavern's JSONL format. */
export function exportChatJsonl() {
  if (!store.chat) return;
  const lines = [
    JSON.stringify({
      user_name: store.userName,
      character_name: store.group?.data.name ?? store.char?.data.name,
      create_date: new Date(store.chat.data.created_at).toISOString(),
      chat_metadata: { note_prompt: store.chat.data.author_note ?? '', note_depth: store.chat.data.an_depth ?? 4 },
    }),
    ...store.messages.map((m) =>
      JSON.stringify({
        name: m.data.name,
        is_user: m.data.role === 'user',
        is_system: m.data.role === 'system' || !!m.data.hidden,
        send_date: new Date(m.data.created).toISOString(),
        mes: m.data.swipes[m.data.swipe_id],
        swipes: m.data.swipes,
        swipe_id: m.data.swipe_id,
        extra: { reasoning: m.data.swipe_info?.[m.data.swipe_id]?.reasoning },
      }),
    ),
  ];
  downloadText(`${store.chat.data.title.replace(/[^\w\- ]+/g, '_')}.jsonl`, lines.join('\n'), 'application/jsonl');
}

/** Imports a SillyTavern JSONL chat as a new chat of the open character/group. */
export async function importChatFile() {
  if (!store.char && !store.group) return;
  const [file] = await pickFile('.jsonl,.json');
  if (!file) return;
  try {
    const lines = (await file.text()).split('\n').filter((l) => l.trim());
    const rows = lines.map((l) => JSON.parse(l));
    const meta = rows[0]?.mes === undefined ? rows.shift() : {};
    const now = Date.now();
    const data: ChatData = {
      title: file.name.replace(/\.jsonl?$/, ''),
      created_at: now,
      author_note: meta?.chat_metadata?.note_prompt || undefined,
      ...(store.group ? { group_id: store.group.id } : { character_id: store.char!.id }),
    };
    const r = await api.create('chat', data);
    const msgs: Msg[] = rows.map((row, i) => {
      const swipes: string[] = Array.isArray(row.swipes) && row.swipes.length ? row.swipes : [row.mes ?? ''];
      const swipe_id = Math.min(Number(row.swipe_id ?? 0), swipes.length - 1);
      const charId = store.group ? store.groupChars.find((c) => c.data.name === row.name)?.id : store.char?.id;
      return {
        id: uid(),
        seq: i + 1,
        data: {
          role: row.is_user ? 'user' : row.is_system && !row.name ? 'system' : 'char',
          name: row.name ?? '',
          char_id: row.is_user ? undefined : charId,
          swipes,
          swipe_id: swipe_id < 0 ? 0 : swipe_id,
          created: Date.parse(row.send_date) || now,
          hidden: !!row.is_system && !!row.name,
          swipe_info: row.extra?.reasoning ? swipes.map((_, j) => (j === swipe_id ? { reasoning: row.extra.reasoning } : {})) : undefined,
        },
      };
    });
    await api.replaceMessages(r.id, msgs);
    await store.loadChat({ id: r.id, updated_at: r.updated_at, data });
    store.toast(`Imported ${msgs.length} messages`, 'ok');
  } catch (e) {
    store.fail(e);
  }
}
