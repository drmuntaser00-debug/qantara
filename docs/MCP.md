# Qantara MCP server (`qantara-mcp`)

`qantara-mcp` exposes Qantara as a tool for AI assistants that speak the
Model Context Protocol (Claude Desktop, Cursor, and other MCP clients) over
stdio.

## Build

```bash
cargo build --release --bin qantara-mcp
```

The binary is `target/release/qantara-mcp` (`qantara-mcp.exe` on Windows).
No external crates are used; the MCP server is std-only like the rest of
Qantara.

## Protocol

- Transport: stdio, newline-delimited JSON-RPC 2.0 (one JSON message per line).
- Replies are flushed after each message. Only JSON-RPC messages go to stdout;
  logs go to stderr.
- Handled methods: `initialize`, `notifications/initialized` (and any other
  `notifications/*`, ignored with no reply), `ping`, `tools/list`, `tools/call`.
- Unknown methods with an `id` get a JSON-RPC error (-32601); malformed JSON
  gets -32700.
- Flags: `--help`, `--version`, `--stdio` (default).

## Tools

| Tool | Arguments | Result |
|---|---|---|
| `convert` | `path` or `source` (+ optional `filename`) | Generated standalone Rust (std only). Same single-file / local-import merge rules as the CLI. |
| `check` | `path` or `source` (+ optional `filename`) | `ok`, or an error message with the line number. |
| `verify` | `path` or `source`, optional `expected_stdout` | Converts, compiles the generated Rust with `rustc` in a temp dir, runs it, runs the original Python with `python3` when available, and returns a compact JSON summary: `compiled`, `output_match`, `diffs`, `rust_stdout`, `python_stdout`, etc. If `rustc` or `python3` is missing the summary says so. |
| `repair_request` | `path` or `source`, optional `filename`, `lang` | JSON repair payload: `{file, language, source, errors:[{code,line,column,message,help}], supported:[...]}` — ready to hand to an AI model. |
| `try_fix` | `path` or `source`, optional `filename`, `lang` | Converts a revised source and returns JSON `{ok:true, rust:"..."}` or `{ok:false, errors:[{code,line,column,message,help}]}`. |
| `version` | none | `qantara <version>`. |

Tool failures are returned as `isError: true` content.

Repair flow with an AI client: call `repair_request` on source that fails conversion, rewrite the source inside the returned `supported` subset, then call `try_fix` with the revised source. The CLI exposes the same payload to any external command through `--repair-cmd <command>` (or `QANTARA_REPAIR_CMD`) and `--repair-rounds N` (default 2).

## Register in Claude Desktop

Edit `~/Library/Application Support/Claude/claude_desktop_config.json` (macOS)
or `%APPDATA%\Claude\claude_desktop_config.json` (Windows):

```json
{
  "mcpServers": {
    "qantara": {
      "command": "/absolute/path/to/qantara/target/release/qantara-mcp"
    }
  }
}
```

## Register in Cursor

Edit `.cursor/mcp.json` in a project or `~/.cursor/mcp.json` globally:

```json
{
  "mcpServers": {
    "qantara": {
      "command": "/absolute/path/to/qantara/target/release/qantara-mcp"
    }
  }
}
```

Restart the app, then ask e.g. "convert examples/prices.py to Rust and verify
the output matches Python".


## Streamable HTTP transport (claude.ai / ChatGPT connectors)

`qantara-mcp --http [addr:port]` serves MCP over minimal HTTP/1.1 (std only,
default `127.0.0.1:8765`, one request per connection):

- `POST /mcp`: JSON-RPC 2.0 message body (or a JSON array batch), responds with
  `application/json`; notifications get `202 Accepted` with an empty body.
- `GET /mcp`: `405 Method Not Allowed` (`Allow: POST, OPTIONS`).
- `OPTIONS /mcp`: `204` preflight with CORS headers.
- `GET /health`: `200` with body `ok`.
- Request body limit: 2 MB (`413` beyond that).

Security:

- Binds to `127.0.0.1` by default. Behind a tunnel or reverse proxy (run by you,
  e.g. `cloudflared tunnel --url http://127.0.0.1:8765` or `ngrok http 8765`)
  claude.ai / ChatGPT can reach it over HTTPS at `https://<host>/mcp`.
- Set `QANTARA_MCP_TOKEN` to require `Authorization: Bearer <token>` (or
  `?token=<token>`); other requests get `401`.
- `Origin` header is validated: only `localhost`, `127.0.0.1` and `[::1]`
  origins are allowed, others get `403` unless `QANTARA_MCP_ALLOW_ORIGIN` is set
  (a single origin or `*`).
- Remote connector config example:

```json
{
  "mcpServers": {
    "qantara": {
      "url": "https://your-tunnel-host.example/mcp"
    }
  }
}
```

Quick check:

```bash
./target/release/qantara-mcp --http 127.0.0.1:8765
curl -s http://127.0.0.1:8765/health
curl -s -X POST http://127.0.0.1:8765/mcp -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```
