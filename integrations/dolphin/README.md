# Dolphin KFileMetaData extractor for ticketry

KDE Dolphin integration that exposes **Status**, **Assignee**, **Priority**, and
**Labels** metadata for ticketry entity files (`*.task.md`, `*.milestone.md`,
`*.doc.md`, `*.decision.md`) via a [KFileMetaData](https://api.kde.org/kfilemetadata-index.html)
extractor plugin.

Parsing is delegated to [`ticketry-meta`](../../crates/ticketry-meta/) through the
[`ticketry-meta-cli`](../../crates/ticketry-meta-cli/) helper binary (same approach
as the [Nautilus integration](../nautilus/)).

## Requirements

- **KDE Frameworks 6** with `KF6::FileMetaData` development headers
  (`libkf6filemetadata-dev` / `kfilemetadata-dev` on many distros).
- **Qt 6** development packages.
- **CMake** and **ECM** (Extra CMake Modules).
- **`ticketry-meta-cli`** on `PATH` (or set `TICKETRY_META_CLI` to its full path).

Dolphin/KDE runtime is **not** required to run the Python unit tests.

## Registered metadata properties

The plugin registers four logical ticket fields. They are stored using standard
KFileMetaData property types so Dolphin and Baloo can index them:

| Ticket field | KFileMetaData property | Dolphin details label |
|--------------|------------------------|------------------------|
| Status       | `Subject`              | Subject                |
| Assignee     | `Author`               | Author                 |
| Priority     | `Description`          | Description            |
| Labels       | `Keywords`             | Keywords               |

The C++ extractor only runs for filenames ending in `.task.md`, `.milestone.md`,
`.doc.md`, or `.decision.md` (even when the MIME type is `text/plain` or
`text/markdown`).

## Build

From the repository root:

```bash
# Build the metadata CLI helper
cargo install --path crates/ticketry-meta-cli

# Build the KFileMetaData plugin (user-local install prefix)
cd integrations/dolphin
cmake -B build -DCMAKE_INSTALL_PREFIX="$HOME/.local"
cmake --build build
```

## Install

```bash
bash integrations/dolphin/install.sh
```

This copies `libkfilemetadata_ticketryextractor.so` into
`~/.local/lib/qt6/plugins/kf6/kfilemetadata/`.

Restart Dolphin after installing. In Dolphin's details panel (or configurable
columns, depending on your Plasma version), look for **Subject**, **Author**,
**Description**, and **Keywords** on ticket files.

### Manual install

After building, copy the plugin module to your KF6 KFileMetaData plugin directory:

- User: `~/.local/lib/qt6/plugins/kf6/kfilemetadata/`
- System: `/usr/lib/x86_64-linux-gnu/qt6/plugins/kf6/kfilemetadata/` (path may vary)

## How it works

1. Baloo/Dolphin selects the plugin for `text/markdown` / `text/plain` files.
2. `TicketryExtractor::extract` checks the filename suffix.
3. The plugin runs `ticketry-meta-cli <path>` and parses JSON output.
4. Four metadata properties are added to the `ExtractionResult`.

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

Python (filename detection, property mapping, optional CLI integration):

```bash
cargo build -p ticketry-meta-cli
python3 -m unittest discover -s integrations/dolphin/tests -v
```

KDE/Dolphin is not required for these tests.