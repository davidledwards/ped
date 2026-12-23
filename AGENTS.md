# AGENTS.md

See [DESIGN.md](DESIGN.md) for the rationale behind the buffer, canvas, rendering, key binding, controller, syntax, and search designs.

## Constraints

- Building things by hand is a deliberate goal. Do not add crates by default, rather ask before doing so. Solve problems with `std` and the existing dependencies.
- `unsafe` is confined to `buffer.rs` (gap buffer) and `term.rs` (termios/signals). Keep it there, and extend `buffer.rs` tests when touching it.
- Unix only (macOS, Linux). CI also targets `i686-unknown-linux-gnu`, so `usize` is 32 bits there. Watch for overflow and lossy casts.
- `build.rs` shells out to `git`, so the build fails outside a git checkout that has at least one commit.
- `ped` takes over the TTY (raw mode, alternate screen). Do not run it from an agent. To inspect behavior, use the non-interactive flags such as `--keys`, `--ops`, `--bindings`, `--theme`, and `--describe OP`; add `--bare` to ignore user config.

## Architecture rules

- Every buffer mutation goes through `Editor`'s insert/remove primitives, which handle undo, the dirty clock, token span adjustment, and rendering. Don't change an editor's `Buffer` any other way.
- Editing operations (`op.rs`) see only `Environment`. They never reach `Controller` or `Workspace` internals. Anything that needs user input returns an `Action` carrying a `Question` (`question.rs`); the controller drives the prompt.
- Core objects are shared as `Rc<RefCell<_>>` (`*Ref` aliases). Never hold a borrow across calls that can re-enter, such as workspace resize, view reattachment, or redraw.
- Display writes go to the canvas back grid, and the diff reaches the terminal only on draw. Once the editor is running, send all output through the canvas and `Writer`, not straight to stdout.
- The buffer stores `char`s, but display columns come from `etc::char_width` because wide characters take two cells. Never assume one char equals one column.
- Syntax definitions live in a separate repository and load at runtime. None ship with this repo.

## Adding an operation

1. Write the function in `op.rs`.
2. Register it in `OP_MAPPINGS` with a description. That description feeds `--describe` and the in-editor help.
3. Add a default binding in `Configuration::DEFAULT_BINDINGS` (`config.rs`), and update the array lengths for both constants.

CLI flag changes also need a matching edit to `src/include/usage.in`.

## Changes

Add user-visible changes to the topmost release section of `CHANGELOG.md`.
