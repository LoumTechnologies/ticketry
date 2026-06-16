# Nautilus column provider for ticketry

GNOME Nautilus extension that adds **Status**, **Assignee**, **Priority**, and
**Labels** columns for ticketry entity files (`*.task.md`, `*.milestone.md`,
`*.doc.md`, `*.decision.md`) in list view.

Parsing is delegated to [`ticketry-meta`](../../crates/ticketry-meta/) via the
[`ticketry-meta-cli`](../../crates/ticketry-meta-cli/) helper binary so the
extension stays small and matches the Rust parser.

## Requirements

- **Nautilus** with the separate [**nautilus-python**](https://gitlab.gnome.org/GNOME/nautilus-python)
  package (Python extensions are not built into Nautilus 4.x; install
  `python3-nautilus` / `nautilus-python` from your distro).
- **PyGObject** (`python3-gi`) with Nautilus introspection bindings.
- **`ticketry-meta-cli`** on `PATH` (or set `TICKETRY_META_CLI` to its full path).

### Nautilus version notes

| Nautilus | GNOME | Python extensions |
|----------|-------|-------------------|
| 3.x      | ≤ 42  | Built-in `nautilus-python` on many distros |
| 4.x      | ≥ 43  | Requires the standalone `nautilus-python` package |

Column providers use the Nautilus 4.0 API (`ColumnProvider` + `InfoProvider`).
Menu-related API differences between Nautilus 3 and 4 do not affect this extension.

## Install

From the repository root:

```bash
# Build and install the metadata CLI helper
cargo install --path crates/ticketry-meta-cli

# Install the Nautilus extension for the current user
bash integrations/nautilus/install.sh

# Restart Nautilus so it loads the extension
nautilus -q
```

Enable the new columns in Nautilus list view: right-click a column header →
choose **Status**, **Assignee**, **Priority**, and **Labels**.

### Manual install

Copy both Python files into a `nautilus-python/extensions` directory:

- `$XDG_DATA_HOME/nautilus-python/extensions/` (usually `~/.local/share/nautilus-python/extensions/`)
- or a system path such as `/usr/share/nautilus-python/extensions/`

Files to copy:

- `ticketry-columns.py`
- `ticketry_meta_columns.py`

## How it works

1. Nautilus calls `TicketryColumnExtension.update_file_info` for each file.
2. For ticket filenames, the extension runs `ticketry-meta-cli <path>`.
3. The CLI prints JSON: `{"status","assignee","priority","labels"}`.
4. Values are attached as string attributes and shown in the registered columns.

Results are cached per file path for the lifetime of the extension instance.

## Configuration

| Variable | Purpose |
|----------|---------|
| `TICKETRY_META_CLI` | Full path to `ticketry-meta-cli` when it is not on `PATH` |

## Tests

Rust (column mapping + CLI contract):

```bash
cargo test -p ticketry-meta-cli
cargo test -p ticketry-meta
```

Python (filename detection, column mapping, optional CLI integration):

```bash
cargo build -p ticketry-meta-cli
python3 -m unittest discover -s integrations/nautilus/tests -v
# or: pytest integrations/nautilus/tests/
```

Nautilus itself is not required for these tests.