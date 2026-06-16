# Windows Explorer property handler for ticketry

Windows Shell integration that exposes **Status**, **Assignee**, **Priority**, and
**Labels** metadata for ticketry entity files (`*.task.md`, `*.milestone.md`,
`*.doc.md`, `*.decision.md`) via an [`IPropertyStore`](https://learn.microsoft.com/en-us/windows/win32/api/propsys/nn-propsys-ipropertystore)
in-process COM property handler.

Parsing is delegated to [`ticketry-meta`](../../crates/ticketry-meta/) through the
[`ticketry-meta-cli`](../../crates/ticketry-meta-cli/) helper binary (same approach
as the [Nautilus](../nautilus/) and [Dolphin](../dolphin/) integrations).

## Requirements

- **Windows 10/11** with the Desktop Shell.
- **Visual Studio 2022** (or Build Tools) with the **Desktop development with C++**
  workload and **Windows SDK**.
- **CMake** 3.20+.
- **`ticketry-meta-cli.exe`** on `PATH` (or set `TICKETRY_META_CLI` to its full path).

Windows is **not** required to run the Python unit tests (they cover the parsing
and property-mapping layer only).

## Registered metadata properties

The handler implements `IPropertyStore`, `IInitializeWithFile`, and
`IInitializeWithStream`. It registers four logical ticket fields using standard
Windows Shell property keys so Explorer Details columns and the properties pane
can display them:

| Ticket field | Windows property (PKEY) | Explorer Details label |
|--------------|-------------------------|-------------------------|
| Status       | `System.Subject`        | Subject                 |
| Assignee     | `System.Author`         | Author                  |
| Priority     | `System.Comment`        | Comment                 |
| Labels       | `System.Keywords`       | Keywords                |

The handler only runs for filenames ending in `.task.md`, `.milestone.md`,
`.doc.md`, or `.decision.md`.

**CLSID:** `{8F3E2A1B-4C5D-6E7F-8091-A2B3C4D5E6F7}`

## Build

From the repository root (on Windows):

```powershell
# Build the metadata CLI helper
cargo install --path crates/ticketry-meta-cli

# Build the property handler DLL (64-bit)
cd integrations/windows-explorer
cmake -B build -A x64
cmake --build build --config Release
```

The DLL is written to `build/bin/Release/TicketryPropertyHandler.dll` (or
`build/bin/TicketryPropertyHandler.dll` for single-config generators).

## Install

Register the in-process server and property-handler associations (requires an
elevated PowerShell or Command Prompt for `HKCR` writes):

```powershell
powershell -ExecutionPolicy Bypass -File integrations/windows-explorer/install.ps1
```

Or manually:

```powershell
regsvr32 integrations/windows-explorer/build/bin/Release/TicketryPropertyHandler.dll
```

`regsvr32` calls `DllRegisterServer`, which:

1. Registers the COM class under `HKCR\CLSID\{8F3E2A1B-4C5D-6E7F-8091-A2B3C4D5E6F7}`.
2. Associates the handler with `.task.md`, `.milestone.md`, `.doc.md`, and
   `.decision.md` under `HKCR\<ext>\ShellEx\PropertyHandler`.

### Uninstall

```powershell
powershell -ExecutionPolicy Bypass -File integrations/windows-explorer/install.ps1 -Unregister
```

Or:

```powershell
regsvr32 /u integrations/windows-explorer/build/bin/Release/TicketryPropertyHandler.dll
```

Restart Explorer (or sign out/in) after installing. In File Explorer **Details**
view, right-click the column header and add **Subject**, **Author**, **Comment**,
and **Keywords** for ticket files.

## How it works

1. Explorer loads `TicketryPropertyHandler.dll` for matching extensions.
2. `TicketryPropertyHandler` is created via `IClassFactory`.
3. Explorer calls `IInitializeWithFile` (or `IInitializeWithStream` for indexed
   content); the handler writes stream data to a temp file when needed.
4. The handler runs `ticketry-meta-cli <path>` and parses JSON output.
5. Four `PROPVARIANT` string values are exposed through `IPropertyStore::GetValue`.

## Configuration

| Variable | Purpose |
|----------|---------|
| `TICKETRY_META_CLI` | Full path to `ticketry-meta-cli.exe` when it is not on `PATH` |

## Tests

Rust (column mapping + CLI contract):

```bash
cargo test -p ticketry-meta-cli
cargo test -p ticketry-meta
```

Python (filename detection, property mapping, optional CLI integration):

```bash
cargo build -p ticketry-meta-cli
python3 -m unittest discover -s integrations/windows-explorer/tests -v
```

Windows/Explorer is not required for these tests.