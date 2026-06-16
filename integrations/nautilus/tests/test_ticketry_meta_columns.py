"""Unit tests for ticket column extraction (no Nautilus required)."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

# Import helpers from the integration package root.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from ticketry_meta_columns import (  # noqa: E402
    ATTR_ASSIGNEE,
    ATTR_LABELS,
    ATTR_PRIORITY,
    ATTR_STATUS,
    column_values_from_meta,
    format_labels,
    is_ticket_filename,
    read_columns_from_cli,
)

SAMPLE_TASK = """\
---
id: 550e8400-e29b-41d4-a716-446655440000
slug: task-42
status: in-progress
title: Example ticket
assignee: alice
labels:
- backend
- urgent
priority: high
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-06-01T12:00:00Z'
---

Body text here.
"""


class TicketFilenameTests(unittest.TestCase):
    def test_recognizes_ticket_extensions(self) -> None:
        self.assertTrue(is_ticket_filename("work/task-1.task.md"))
        self.assertTrue(is_ticket_filename("work/milestone-1.milestone.md"))
        self.assertTrue(is_ticket_filename("work/doc-1.doc.md"))
        self.assertTrue(is_ticket_filename("work/decision-1.decision.md"))

    def test_rejects_non_ticket_files(self) -> None:
        self.assertFalse(is_ticket_filename("README.md"))
        self.assertFalse(is_ticket_filename("work/task-1.md"))


class ColumnValueTests(unittest.TestCase):
    def test_column_values_from_meta(self) -> None:
        meta = {
            "status": "in-progress",
            "assignee": "alice",
            "priority": "high",
            "labels": ["backend", "urgent"],
        }
        values = column_values_from_meta(meta)
        self.assertEqual(values[ATTR_STATUS], "in-progress")
        self.assertEqual(values[ATTR_ASSIGNEE], "alice")
        self.assertEqual(values[ATTR_PRIORITY], "high")
        self.assertEqual(values[ATTR_LABELS], "backend, urgent")

    def test_missing_optional_fields_are_empty(self) -> None:
        values = column_values_from_meta({"status": "todo"})
        self.assertEqual(values[ATTR_STATUS], "todo")
        self.assertEqual(values[ATTR_ASSIGNEE], "")
        self.assertEqual(values[ATTR_PRIORITY], "")
        self.assertEqual(values[ATTR_LABELS], "")

    def test_format_labels_handles_scalar(self) -> None:
        self.assertEqual(format_labels("solo"), "solo")
        self.assertEqual(format_labels(None), "")
        self.assertEqual(format_labels([]), "")


class CliIntegrationTests(unittest.TestCase):
    def test_read_columns_from_built_cli(self) -> None:
        repo_root = Path(__file__).resolve().parents[3]
        cli = repo_root / "target" / "debug" / "ticketry-meta-cli"
        if not cli.is_file():
            self.skipTest("ticketry-meta-cli not built; run `cargo build -p ticketry-meta-cli`")

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "task-99.task.md"
            path.write_text(SAMPLE_TASK, encoding="utf-8")
            values = read_columns_from_cli(str(path), str(cli))
            assert values is not None
            self.assertEqual(values[ATTR_STATUS], "in-progress")
            self.assertEqual(values[ATTR_ASSIGNEE], "alice")
            self.assertEqual(values[ATTR_PRIORITY], "high")
            self.assertEqual(values[ATTR_LABELS], "backend, urgent")

    def test_cli_json_contract(self) -> None:
        repo_root = Path(__file__).resolve().parents[3]
        cli = repo_root / "target" / "debug" / "ticketry-meta-cli"
        if not cli.is_file():
            self.skipTest("ticketry-meta-cli not built")

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "task-1.task.md"
            path.write_text(SAMPLE_TASK, encoding="utf-8")
            completed = subprocess.run(
                [str(cli), str(path)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(completed.returncode, 0, completed.stderr)
            data = json.loads(completed.stdout)
            self.assertEqual(
                set(data.keys()),
                {"status", "assignee", "priority", "labels"},
            )


if __name__ == "__main__":
    unittest.main()