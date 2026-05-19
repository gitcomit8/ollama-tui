# ollama-tui

`ollama-tui` is a polished terminal chat client for local Ollama models. It uses
a Codex-like layout with saved chats, a model picker, streaming responses, mouse
support, and a btop-inspired terminal palette.

## Requirements

- Rust 1.95 or newer
- Ollama installed locally
- At least one pulled model, for example:

```sh
ollama pull llama3.2
```

The app uses `http://localhost:11434` by default. Set `OLLAMA_HOST` to point at a
different local Ollama server.

## Run

```sh
cargo run
```

Sessions are saved as JSON under your platform local data directory:

```text
<data-local-dir>/ollama-tui/sessions.json
```

Set `OLLA_DATA_DIR` to choose a different storage root.

## Keys

- `Enter`: send the current prompt
- `Alt+Enter` or `Shift+Enter`: insert a newline when supported by the terminal
- `Tab` / `Shift+Tab`: move focus between sessions, models, and composer
- `Up` / `Down`: move selection or scroll the transcript
- `PageUp` / `PageDown`: scroll transcript faster
- `?` or `F1`: show the help overlay
- `Ctrl+N`: new chat
- `Ctrl+S`: rename current chat
- `Ctrl+D`: delete current chat
- `Ctrl+M`: focus model picker
- mouse click: select sessions, models, or the composer
- mouse wheel: scroll the transcript
- `Esc`: cancel streaming or close notice/rename/help state
- `q` with an empty composer, or `Ctrl+C`: quit

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
