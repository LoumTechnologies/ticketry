"""Ticket column helpers for the Nautilus extension (testable without Nautilus)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from typing import Mapping

TICKET_SUFFIXES = (".task.md", ".milestone.md", ".doc.md", ".decision.md")

# Nautilus attribute names (must match ticketry-columns.py).
ATTR_STATUS = "ticketry_status"
ATTR_ASSIGNEE = "ticketry_assignee"
ATTR_PRIORITY = "ticketry_priority"
ATTR_LABELS = "ticketry_labels"

CLI_ENV_VAR = "TICKETRY_META_CLI"


def is_ticket_filename(name: str) -> bool:
    """Return True when `name` looks like a ticketry entity file."""
    return any(name.endswith(suffix) for suffix in TICKET_SUFFIXES)


def format_labels(labels: object) -> str:
    """Format YAML `labels` (list or scalar) for display in a column."""
    if labels is None:
        return ""
    if isinstance(labels, list):
        return ", ".join(str(item) for item in labels)
    return str(labels)


def column_values_from_meta(meta: Mapping[str, object]) -> dict[str, str]:
    """Map parsed frontmatter fields to Nautilus string attributes."""
    priority = meta.get("priority")
    return {
        ATTR_STATUS: str(meta.get("status", "") or ""),
        ATTR_ASSIGNEE: str(meta.get("assignee", "") or ""),
        ATTR_PRIORITY: str(priority) if priority is not None else "",
        ATTR_LABELS: format_labels(meta.get("labels")),
    }


def empty_column_values() -> dict[str, str]:
    return {
        ATTR_STATUS: "",
        ATTR_ASSIGNEE: "",
        ATTR_PRIORITY: "",
        ATTR_LABELS: "",
    }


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
        os.path.join(home, ".local", "bin", "ticketry-meta-cli"),
        "/usr/local/bin/ticketry-meta-cli",
    ):
        if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


def read_columns_from_cli(path: str, cli: str, *, timeout: float = 5.0) -> dict[str, str] | None:
    """Invoke `ticketry-meta-cli` and map JSON output to column attributes."""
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
        ATTR_STATUS: str(data.get("status", "") or ""),
        ATTR_ASSIGNEE: str(data.get("assignee", "") or ""),
        ATTR_PRIORITY: str(data.get("priority", "") or ""),
        ATTR_LABELS: str(data.get("labels", "") or ""),
    }


def read_columns_for_file(path: str, cli: str | None = None) -> dict[str, str]:
    """Best-effort column lookup for a ticket file path."""
    resolved = cli or resolve_cli_path()
    if resolved is None:
        return empty_column_values()
    return read_columns_from_cli(path, resolved) or empty_column_values()