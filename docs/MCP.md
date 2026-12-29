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
| `version` | none | `qantara <version>`. |

Tool failures are returned as `isError: true` content.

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
