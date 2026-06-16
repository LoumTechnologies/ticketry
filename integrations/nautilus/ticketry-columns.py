"""Nautilus column provider for ticketry `.task.md` / `.milestone.md` files."""

from __future__ import annotations

import os
import sys
from typing import List
from urllib.parse import unquote

# Allow importing sibling helpers when installed alongside this file.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from gi.repository import GObject, Nautilus

from ticketry_meta_columns import (
    ATTR_ASSIGNEE,
    ATTR_LABELS,
    ATTR_PRIORITY,
    ATTR_STATUS,
    is_ticket_filename,
    read_columns_for_file,
)

COLUMN_PREFIX = "Ticketry::"


class TicketryColumnExtension(GObject.GObject, Nautilus.ColumnProvider, Nautilus.InfoProvider):
    """Expose status, assignee, priority, and labels columns for ticket files."""

    def __init__(self) -> None:
        super().__init__()
        self._cache: dict[str, dict[str, str]] = {}

    def get_columns(self) -> List[Nautilus.Column]:
        definitions = (
            (ATTR_STATUS, "Status", "Ticket status from YAML frontmatter"),
            (ATTR_ASSIGNEE, "Assignee", "Ticket assignee"),
            (ATTR_PRIORITY, "Priority", "Ticket priority"),
            (ATTR_LABELS, "Labels", "Comma-separated ticket labels"),
        )
        return [
            Nautilus.Column(
                name=f"{COLUMN_PREFIX}{attribute}_column",
                attribute=attribute,
                label=label,
                description=description,
            )
            for attribute, label, description in definitions
        ]

    def update_file_info(self, file: Nautilus.FileInfo) -> None:
        if file.get_uri_scheme() != "file":
            return

        name = file.get_name()
        if not is_ticket_filename(name):
            return

        filename = unquote(file.get_uri()[7:])
        columns = self._cache.get(filename)
        if columns is None:
            columns = read_columns_for_file(filename)
            self._cache[filename] = columns

        for attribute, value in columns.items():
            file.add_string_attribute(attribute, value)