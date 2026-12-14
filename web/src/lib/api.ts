import type { Doc, Msg, ChatSummary } from './types';

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

let onUnauthorized: () => void = () => {};
export function setUnauthorizedHandler(fn: () => void) {
  onUnauthorized = fn;
}

async function req<T>(method: string, url: string, body?: unknown, raw = false): Promise<T> {
  const init: RequestInit = { method, credentials: 'same-origin', headers: {} };
  if (body instanceof Blob || body instanceof ArrayBuffer) {
    init.body = body;
  } else if (body !== undefined) {
    (init.headers as Record<string, string>)['content-type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  const res = await fetch('/api' + url, init);
  if (!res.ok) {
    if (res.status === 401 && !url.startsWith('/auth/')) onUnauthorized();
    let msg = res.statusText;
    try {
      msg = (await res.json()).error ?? msg;
    } catch {}
    throw new ApiError(res.status, msg);
  }
  if (raw) return res as unknown as T;
  return res.json();
}

export const api = {
  get: <T>(url: string) => req<T>('GET', url),
  post: <T>(url: string, body?: unknown) => req<T>('POST', url, body),
  put: <T>(url: string, body?: unknown) => req<T>('PUT', url, body),
  del: <T>(url: string) => req<T>('DELETE', url),
  raw: (method: string, url: string, body?: unknown) => req<Response>(method, url, body, true),

  list: <T>(kind: string, full = false) => req<Doc<T>[]>('GET', `/docs/${kind}${full ? '?full=1' : ''}`),
  doc: <T>(kind: string, id: string) => req<Doc<T>>('GET', `/docs/${kind}/${id}`),
  create: (kind: string, data: unknown) => req<{ id: string; updated_at: number }>('POST', `/docs/${kind}`, data),
  save: (kind: string, id: string, data: unknown) =>
    req<{ id: string; updated_at: number }>('PUT', `/docs/${kind}/${id}`, data),
  remove: (kind: string, id: string) => req('DELETE', `/docs/${kind}/${id}`),

  chats: (q: { character_id?: string; group_id?: string }) =>
    req<ChatSummary[]>('GET', '/chats?' + new URLSearchParams(q as Record<string, string>)),
  messages: (chatId: string) => req<Msg[]>('GET', `/chats/${chatId}/messages`),
  putMessage: (chatId: string, m: Msg) => req('PUT', `/chats/${chatId}/messages/${m.id}`, { seq: m.seq, data: m.data }),
  delMessage: (chatId: string, id: string) => req('DELETE', `/chats/${chatId}/messages/${id}`),
  replaceMessages: (chatId: string, msgs: Msg[]) =>
    req('PUT', `/chats/${chatId}/messages`, msgs.map((m) => ({ id: m.id, seq: m.seq, data: m.data }))),

  uploadBlob: (file: Blob) => req<{ id: string }>('POST', '/blobs', file),
};

export const blobUrl = (id?: string) => (id ? `/api/blobs/${id}` : '');

export function uid(): string {
  return crypto.randomUUID().replaceAll('-', '');
}

export function download(url: string) {
  const a = document.createElement('a');
  a.href = url;
  a.download = '';
  document.body.appendChild(a);
  a.click();
  a.remove();
}

export function downloadText(name: string, text: string, type = 'application/json') {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function pickFile(accept: string, multiple = false): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.multiple = multiple;
    input.onchange = () => resolve(Array.from(input.files ?? []));
    input.click();
  });
}
