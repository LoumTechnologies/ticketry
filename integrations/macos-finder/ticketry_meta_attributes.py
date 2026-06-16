"""Spotlight / Finder metadata helpers for the macOS integration (testable without macOS)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from typing import Mapping

TICKET_SUFFIXES = (".task.md", ".milestone.md", ".doc.md", ".decision.md")

# Logical ticket fields exposed by the integration.
ATTR_STATUS = "status"
ATTR_ASSIGNEE = "assignee"
ATTR_PRIORITY = "priority"
ATTR_LABELS = "labels"

REGISTERED_ATTRIBUTES = (
    ATTR_STATUS,
    ATTR_ASSIGNEE,
    ATTR_PRIORITY,
    ATTR_LABELS,
)

# Custom Spotlight MDItem keys (reverse-DNS, underscore form for schema.xml).
MDITEM_STATUS = "com_ticketry_status"
MDITEM_ASSIGNEE = "com_ticketry_assignee"
MDITEM_PRIORITY = "com_ticketry_priority"
MDITEM_LABELS = "com_ticketry_labels"

ATTRIBUTE_TO_MDITEM = {
    ATTR_STATUS: MDITEM_STATUS,
    ATTR_ASSIGNEE: MDITEM_ASSIGNEE,
    ATTR_PRIORITY: MDITEM_PRIORITY,
    ATTR_LABELS: MDITEM_LABELS,
}

# Finder column labels shown when the attributes are enabled in list view.
FINDER_COLUMN_LABELS = {
    ATTR_STATUS: "Ticketry Status",
    ATTR_ASSIGNEE: "Ticketry Assignee",
    ATTR_PRIORITY: "Ticketry Priority",
    ATTR_LABELS: "Ticketry Labels",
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


def attributes_from_meta(meta: Mapping[str, object]) -> dict[str, str]:
    """Map parsed frontmatter fields to logical ticket metadata attributes."""
    priority = meta.get("priority")
    return {
        ATTR_STATUS: str(meta.get("status", "") or ""),
        ATTR_ASSIGNEE: str(meta.get("assignee", "") or ""),
        ATTR_PRIORITY: str(priority) if priority is not None else "",
        ATTR_LABELS: format_labels(meta.get("labels")),
    }


def mditems_from_attributes(attributes: Mapping[str, str]) -> dict[str, str]:
    """Map logical attributes to Spotlight MDItem keys for Finder columns."""
    return {
        mditem: str(attributes.get(logical, "") or "")
        for logical, mditem in ATTRIBUTE_TO_MDITEM.items()
    }


def empty_attributes() -> dict[str, str]:
    return {key: "" for key in REGISTERED_ATTRIBUTES}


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


def read_attributes_from_cli(path: str, cli: str, *, timeout: float = 5.0) -> dict[str, str] | None:
    """Invoke `ticketry-meta-cli` and map JSON output to metadata attributes."""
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


def read_attributes_for_file(path: str, cli: str | None = None) -> dict[str, str]:
    """Best-effort metadata lookup for a ticket file path."""
    resolved = cli or resolve_cli_path()
    if resolved is None:
        return empty_attributes()
    return read_attributes_from_cli(path, resolved) or empty_attributes()