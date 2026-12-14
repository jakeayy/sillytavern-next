# SillyTavern Next

A single-binary roleplay chat frontend inspired by [SillyTavern](https://github.com/SillyTavern/SillyTavern). The server is Rust (axum + SQLite), the UI is Svelte 5, and both ship as one ~15 MB executable.

## Features

- Characters: TavernAI V1/V2/V3 cards (PNG and JSON), editor, alternate greetings, embedded lorebooks, PNG/JSON export, favorites, tags.
- Chats: streaming, swipes, regenerate, continue, impersonate, edit, delete, hide from prompt, branching, multiple chats per character, SillyTavern `.jsonl` import/export.
- Group chats with natural, round-robin or manual speaker selection.
- World info / lorebooks: keywords, regex keys, secondary-key logic, constant entries, positions (before/after character, author's note, at depth), recursion, token budget. Imports SillyTavern world files.
- Personas, author's note, character notes at depth, SillyTavern macros (`{{char}}`, `{{user}}`, `{{random::a::b}}`, `{{roll:d20}}`, `{{time}}`, …).
- APIs: any OpenAI-compatible chat API (DeepSeek, OpenRouter, OpenAI, Google, NanoGPT, Ollama, llama.cpp, KoboldCpp), Anthropic Claude, and text completion with instruct templates (ChatML, Llama 3, Mistral, Gemma, Alpaca, Vicuna).
- Prompt inspector showing the exact request and token estimate.
- chub.ai: search, filters, one-click import of characters and lorebooks, update an imported character from chub.
- Sync codes: link a new browser without the password, or merge data between two servers.
- Password login, API keys stored only on the server, backup/restore.

## Run with Docker

```bash
docker run -d --name stnext --restart unless-stopped -p 8000:8000 -v stnext-data:/data ghcr.io/jakeayy/sillytavern-next:latest
```

Open `http://your-server:8000`. On first visit you choose the password. To fix it in advance, add `-e STN_PASSWORD=...`.

The image is built by GitHub Actions on every push to `main`. To build it yourself:

```bash
docker compose up -d --build
```

### Behind a reverse proxy

Terminate HTTPS in Caddy, nginx or Traefik and set `STN_TRUST_PROXY=1` and `STN_SECURE_COOKIES=1`. Disable response buffering so streaming works. Caddy example:

```
tavern.example.com {
	reverse_proxy 127.0.0.1:8000 {
		flush_interval -1
	}
}
```

## Run without Docker

Requires Rust 1.85+ and Node 20+.

```bash
cd web && npm ci && npm run build && cd ..
cargo build --release
./target/release/stnext
```

## Configuration

| Variable | Default | Purpose |
| --- | --- | --- |
| `STN_PORT` | `8000` | Listen port |
| `STN_HOST` | `0.0.0.0` | Listen address |
| `STN_DATA` | `./data` (`/data` in Docker) | Database location |
| `STN_PASSWORD` | unset | Fixed password. When unset, the first password entered becomes the password. |
| `STN_NO_AUTH` | off | Disable login. Only for local use. |
| `STN_TRUST_PROXY` | off | Read client IPs from `X-Forwarded-For` (rate limiting). |
| `STN_SECURE_COOKIES` | off | Mark the session cookie `Secure` (HTTPS only). |
| `RUST_LOG` | `stnext=info` | Log level |

All data lives in one SQLite file, `stnext.db`, in the data directory.

## Sync codes

Open **Sync & backup** and press **Generate sync code**. A code is valid for 15 minutes and works once.

- **Another device, same server:** open the server URL and choose "Use a sync code instead" on the sign-in screen. The "Copy server + code" link fills it in automatically.
- **Two servers (for example a laptop and a VPS):** generate the code on the server that the other one can reach, usually the VPS. On the other server, enter its URL and the code and press **Sync now**. Both sides end up with the union of their data; for items changed on both, the newer version wins. Deletions sync too. API keys are included only if you tick the box.

## Cost control and cut-off replies

Replies that stop mid-sentence usually hit the response token limit. This is common with reasoning models such as DeepSeek, because reasoning tokens count against the same limit. The defaults avoid this without spending more:

- **Max response tokens** defaults to 1500. It is a ceiling: you pay only for tokens the model actually generates.
- When a reply is still cut off (`finish_reason: length`), it is trimmed to the last full sentence and a **Continue** button appears. Nothing is sent automatically.
- **Auto-continue** is off by default. Each continuation re-sends the prompt, though DeepSeek bills repeated prompt prefixes at the cheaper cache-hit rate.
- When the context is full, old messages are dropped in batches (**History trim step**). The prompt start then stays identical across turns, so provider prompt caching keeps working. SillyTavern drops one message per turn, which changes the prefix every time.
- Unchecked samplers are not sent, nothing runs in the background, and model lists load only on request.
- Token usage, including cached and reasoning tokens, is shown under each reply. The prompt inspector shows an estimate before you send.

## Development

```bash
cargo run                 # API on :8000
cd web && npm run dev     # UI on :5173, proxies /api to :8000
cargo test
cd web && npm run check
```

## License

MIT
