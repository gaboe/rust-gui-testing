# rust-gui-testing

Headless checks for GUI apps. An agent runs an app with no window, dumps its
element tree as JSON, drives it with a JSON script, and gets a PNG where the
backend renders one.

| Crate | What it is |
| --- | --- |
| `rust-gui-testing-core` | Script, tree and report formats, the run loop, the CLI. No GUI dependencies. |
| `rust-gui-testing-nsh` | Driver for nsh apps on the nsh engine. Tree from `layout_nodes`. No PNG (nsh has no headless renderer). |
| `rust-gui-testing-gpui` | Driver for GPUI apps on the headless test platform. `ProbeExt::probe` tags elements. PNG on macOS. |

## Run a script

```sh
cargo run -p rust-gui-testing-gpui --example counter -- \
  --script crates/rust-gui-testing-gpui/examples/counter.json --out /tmp/rgt-gpui
```

Each step prints one JSON line on stdout and in `<out>/report.jsonl`. Exit codes:
0 every step passed, 1 a step failed (the run stops there), 2 bad arguments,
a bad script, or a driver that cannot start.

## Script

```json
{ "size": [1480, 960], "steps": [
  { "press": "id:inc" },
  { "type": ["id:name", "Ada"] },
  { "key": "cmd-f" },
  { "scroll": ["id:list", 0, -240] },
  { "hover": "id:row-3" },
  { "wait_for": "text:Count: 1", "timeout_ms": 5000 },
  { "tree": "after-add" },
  { "png": "after-add" }
] }
```

The tree format is `rust-gui-testing/tree@1`. Selectors follow each backend:
nsh takes its own selector syntax; GPUI takes `id:`, `text:`, `label:` or a bare
string (id, then label, then text). A selector must match exactly one element.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The workspace lints are copied from gmac. `clippy.toml` and `deny.toml` too.
