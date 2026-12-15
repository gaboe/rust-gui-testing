# rust-gui-testing

Headless checks for GUI apps. An agent runs an app with no window, dumps its
element tree as JSON, drives it with a JSON script, and gets a PNG where the
backend renders one.

| Crate | What it is |
| --- | --- |
| `rust-gui-testing-core` | Script, tree and report formats, the run loop, the CLI. No GUI dependencies. |
| `rust-gui-testing-nsh` | Driver for nsh apps on the nsh engine. Tree from `layout_nodes`. No PNG (nsh has no headless renderer). |
| `rust-gui-testing-gpui` | Driver for GPUI apps on the headless test platform. `ProbeExt::probe` tags elements. PNG on macOS. With the `driver` feature off (app builds) a probe is the element itself and costs nothing. |

## Run a script

```sh
cargo run -p rust-gui-testing-gpui --example counter -- \
  --script crates/rust-gui-testing-gpui/examples/counter.json --out /tmp/rgt-gpui
```

Each step writes one JSON line to `<out>/report.jsonl` as it ends, then prints
it on stdout. Exit codes: 0 every step passed, 1 a step failed (the run stops
there) or stdout closed, 2 bad arguments, a bad script (a duplicate key counts),
a driver that cannot start, or an `--out` where `report.jsonl` cannot be written
(nothing has run then).

`tree` and `png` steps write `<out>/<step>-tree-<name>.json` and
`<out>/<step>-<name>.png`, with `<step>` the zero-padded step number, so two steps
never share a file. Both draw a fresh frame first.

## Script

```json
{ "size": [1480, 960], "steps": [
  { "press": "id:inc" },
  { "type": ["id:name", "Ada"] },
  { "key": "cmd-f" },
  { "scroll": ["id:list", 0, 240] },
  { "hover": "id:row-3" },
  { "wait_for": "text:Count: 1", "timeout_ms": 5000 },
  { "tree": "after-add" },
  { "png": "after-add" }
] }
```

The tree format is `rust-gui-testing/tree@1`: the window's `viewport` and the nodes.
Selectors follow each backend: nsh takes its own selector syntax; GPUI takes `id:`,
`text:`, `label:` or a bare string (id, then label, then text). A step acts on one
element: zero or several matches among the nodes that are not hidden fail the
step, `wait_for` included.

What a step requires, for both drivers:

- **Not hidden.** A node carries `hidden: true` when nothing of it shows: a clip
  cuts all of it, it is invisible, or (nsh) the screen model does not show it. GPUI
  writes `frame` cut to the visible part. `press`, `hover`, `scroll` and `type`
  fail on a hidden node, and `wait_for` does not accept one. GPUI aims at the center
  of the visible part and asks GPUI's own hit test whether the click reaches the
  probe; an element in front that blocks the mouse fails the step. For nsh,
  `hidden: false` means the node is in nsh's screen model, which includes content
  the user can scroll to, not only what is on screen. For GPUI, `hidden` reflects
  the clipped visible rect.
- **Enabled.** `press` and `type` fail on a node marked `disabled` and send nothing. GPUI
  reads the flag again after the pointer moved onto the probe: a probe that turns
  `disabled` on hover also fails the step.
- **Delivered, not answered.** GPUI: the pointer moves onto the probe first and the
  window is drawn again the way every step draws it (a forced redraw, so a cached view
  records its probes too); the press goes out only if that new frame still has the
  probe, chosen by the same rules as before the move (clipped twins with the same id
  do not count), shown and enabled, and GPUI's hit test says a click at that point
  reaches it (the probe is gone, moved, disabled, or covered after the hover fails the
  step). A `press` proves delivery to the target,
  not an effect: it succeeds on a label nothing listens to, on a click that changes
  nothing, and (known gaps) on a `visibility: hidden` element, whose probe still has
  a hit area, and when an interactive element appears in front of the target on hover
  and takes the click: GPUI exposes no topmost-hitbox query (`HitTest` is
  `pub(crate)`, `Hitbox::is_hovered_at` is the only public test), and every probe has a
  hit area, so the driver cannot tell an interactive overlay from a passive one. An
  overlay that blocks the mouse (`occlude()`) is caught. A script must `wait_for` the
  visible result.
- **Typing.** `type` takes a textbox (GPUI: a probe with `role("textbox")` and
  `value(..)`). Each character must be handled, and the node's `value` must differ
  afterwards, or the step fails. GPUI also fails the step when another probe with
  `role("textbox")` changed its `value` (the click left the focus elsewhere); values
  are compared from after the click. Probes of other roles (a length counter, a
  preview) may change with a correct write. Known gap: a write to a field with no
  probe goes unseen.
- **Scrolling.** `dy > 0` reveals content further down, `dx > 0` content further
  right, in both drivers. A non-zero distance on an axis the target cannot scroll
  fails (nsh knows its scroll views; a GPUI probe declares `scroll_x()` or
  `scroll_y()`), and so does a scroll that moves nothing. GPUI judges each axis
  asked for; when a probe reads no `scroll_offset` and none of its probed children
  keeps its id, a step that asks for `dx` and `dy` together cannot be judged and fails.
  When it asks for one axis and every probed child was replaced, the step counts the
  replacement as a move on that axis, even if the content changed for another reason;
  read the offset with `scroll_offset_with` to judge it exactly.
- **Waiting.** `wait_for` looks at once, then after each clock step, the last one
  landing on `timeout_ms`. A timeout of 0 looks once and does not move the clock.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo dylint --all
cargo test --workspace --locked
```

The workspace lints are copied from gmac. `clippy.toml` and `deny.toml` too.

`cargo dylint --all` runs the gmac lint `large_file`, which denies a production `.rs` file over
800 lines. Install the tools once: `cargo install --locked cargo-dylint@6.6.0 dylint-link@6.6.0`.
