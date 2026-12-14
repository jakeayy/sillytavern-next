import { marked } from 'marked';
import DOMPurify from 'dompurify';

marked.setOptions({ breaks: true, gfm: true });

const QUOTE_RE = /("[^"\n]+"|“[^”\n]+”|«[^»\n]+»)/g;

function wrapQuotes(root: Node) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  while (walker.nextNode()) {
    const n = walker.currentNode as Text;
    if (n.parentElement?.closest('code, pre, q')) continue;
    if (QUOTE_RE.test(n.data)) nodes.push(n);
    QUOTE_RE.lastIndex = 0;
  }
  for (const n of nodes) {
    const frag = document.createDocumentFragment();
    let last = 0;
    n.data.replace(QUOTE_RE, (m, _g, idx: number) => {
      frag.append(n.data.slice(last, idx));
      const q = document.createElement('q');
      q.textContent = m;
      frag.append(q);
      last = idx + m.length;
      return m;
    });
    frag.append(n.data.slice(last));
    n.replaceWith(frag);
  }
}

DOMPurify.addHook('afterSanitizeAttributes', (node) => {
  if (node.tagName === 'A') {
    node.setAttribute('target', '_blank');
    node.setAttribute('rel', 'noopener noreferrer');
  }
});

/** Renders roleplay markdown: *actions* in italics, "speech" highlighted. */
export function renderMarkdown(text: string): string {
  const html = marked.parse(text, { async: false }) as string;
  const clean = DOMPurify.sanitize(html, {
    FORBID_TAGS: ['style', 'script', 'iframe', 'form', 'input', 'textarea', 'button'],
    FORBID_ATTR: ['onerror', 'onload'],
  });
  const tpl = document.createElement('template');
  tpl.innerHTML = clean;
  wrapQuotes(tpl.content);
  return tpl.innerHTML;
}

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}
