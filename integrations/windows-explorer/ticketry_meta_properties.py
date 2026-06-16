"""Windows Explorer property helpers for the IPropertyStore handler (testable without Windows)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from typing import Mapping

TICKET_SUFFIXES = (".task.md", ".milestone.md", ".doc.md", ".decision.md")

# Logical ticket fields exposed by the property handler.
PROP_STATUS = "status"
PROP_ASSIGNEE = "assignee"
PROP_PRIORITY = "priority"
PROP_LABELS = "labels"

REGISTERED_PROPERTIES = (
    PROP_STATUS,
    PROP_ASSIGNEE,
    PROP_PRIORITY,
    PROP_LABELS,
)

# Windows Shell property canonical names (see PropertyKeys.h / README).
WIN_PROPERTY_STATUS = "System.Subject"
WIN_PROPERTY_ASSIGNEE = "System.Author"
WIN_PROPERTY_PRIORITY = "System.Comment"
WIN_PROPERTY_LABELS = "System.Keywords"

PROPERTY_TO_WIN = {
    PROP_STATUS: WIN_PROPERTY_STATUS,
    PROP_ASSIGNEE: WIN_PROPERTY_ASSIGNEE,
    PROP_PRIORITY: WIN_PROPERTY_PRIORITY,
    PROP_LABELS: WIN_PROPERTY_LABELS,
}

CLI_ENV_VAR = "TICKETRY_META_CLI"


def is_ticket_filename(name: str) -> bool:
    """Return True when `name` looks like a ticketry entity file."""
    return any(name.endswith(suffix) for suffix in TICKET_SUFFIXES)


def format_labels(labels: object) -> str:
    """Format YAML `labels` (list or scalar) for metadata display."""
    if labels is None:
        return ""
    if isinstance(labels, list):
        return ", ".join(str(item) for item in labels)
    return str(labels)


def properties_from_meta(meta: Mapping[str, object]) -> dict[str, str]:
    """Map parsed frontmatter fields to logical ticket metadata properties."""
    priority = meta.get("priority")
    return {
        PROP_STATUS: str(meta.get("status", "") or ""),
        PROP_ASSIGNEE: str(meta.get("assignee", "") or ""),
        PROP_PRIORITY: str(priority) if priority is not None else "",
        PROP_LABELS: format_labels(meta.get("labels")),
    }


def empty_properties() -> dict[str, str]:
    return {key: "" for key in REGISTERED_PROPERTIES}


def resolve_cli_path() -> str | None:
    """Locate the `ticketry-meta-cli` binary."""
    override = os.environ.get(CLI_ENV_VAR)
    if override:
        return override if os.path.isfile(override) and os.access(override, os.X_OK) else None

    found = shutil.which("ticketry-meta-cli")
    if found:
        return found

    home = os.path.expanduser("~")
    for candidate in (
        os.path.join(home, ".cargo", "bin", "ticketry-meta-cli"),
        os.path.join(home, ".cargo", "bin", "ticketry-meta-cli.exe"),
        os.path.join(home, ".local", "bin", "ticketry-meta-cli"),
        os.path.join(home, ".local", "bin", "ticketry-meta-cli.exe"),
        "/usr/local/bin/ticketry-meta-cli",
    ):
        if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


def read_properties_from_cli(path: str, cli: str, *, timeout: float = 5.0) -> dict[str, str] | None:
    """Invoke `ticketry-meta-cli` and map JSON output to metadata properties."""
    try:
        completed = subprocess.run(
            [cli, path],
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None

    if completed.returncode != 0:
        return None

    try:
        data = json.loads(completed.stdout)
    except json.JSONDecodeError:
        return None

    return {
        PROP_STATUS: str(data.get("status", "") or ""),
        PROP_ASSIGNEE: str(data.get("assignee", "") or ""),
        PROP_PRIORITY: str(data.get("priority", "") or ""),
        PROP_LABELS: str(data.get("labels", "") or ""),
    }


def read_properties_for_file(path: str, cli: str | None = None) -> dict[str, str]:
    """Best-effort metadata lookup for a ticket file path."""
    resolved = cli or resolve_cli_path()
    if resolved is None:
        return empty_properties()
    return read_properties_from_cli(path, resolved) or empty_properties()