"""Unit tests for ticket metadata extraction (no Windows required)."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from ticketry_meta_properties import (  # noqa: E402
    PROP_ASSIGNEE,
    PROP_LABELS,
    PROP_PRIORITY,
    PROP_STATUS,
    PROPERTY_TO_WIN,
    REGISTERED_PROPERTIES,
    WIN_PROPERTY_ASSIGNEE,
    WIN_PROPERTY_LABELS,
    WIN_PROPERTY_PRIORITY,
    WIN_PROPERTY_STATUS,
    format_labels,
    is_ticket_filename,
    properties_from_meta,
    read_properties_from_cli,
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


class PropertyRegistrationTests(unittest.TestCase):
    def test_registers_four_metadata_properties(self) -> None:
        self.assertEqual(
            REGISTERED_PROPERTIES,
            (PROP_STATUS, PROP_ASSIGNEE, PROP_PRIORITY, PROP_LABELS),
        )
        self.assertEqual(len(PROPERTY_TO_WIN), 4)

    def test_maps_to_windows_shell_property_names(self) -> None:
        self.assertEqual(PROPERTY_TO_WIN[PROP_STATUS], WIN_PROPERTY_STATUS)
        self.assertEqual(PROPERTY_TO_WIN[PROP_ASSIGNEE], WIN_PROPERTY_ASSIGNEE)
        self.assertEqual(PROPERTY_TO_WIN[PROP_PRIORITY], WIN_PROPERTY_PRIORITY)
        self.assertEqual(PROPERTY_TO_WIN[PROP_LABELS], WIN_PROPERTY_LABELS)


class PropertyValueTests(unittest.TestCase):
    def test_properties_from_meta(self) -> None:
        meta = {
            "status": "in-progress",
            "assignee": "alice",
            "priority": "high",
            "labels": ["backend", "urgent"],
        }
        values = properties_from_meta(meta)
        self.assertEqual(values[PROP_STATUS], "in-progress")
        self.assertEqual(values[PROP_ASSIGNEE], "alice")
        self.assertEqual(values[PROP_PRIORITY], "high")
        self.assertEqual(values[PROP_LABELS], "backend, urgent")

    def test_missing_optional_fields_are_empty(self) -> None:
        values = properties_from_meta({"status": "todo"})
        self.assertEqual(values[PROP_STATUS], "todo")
        self.assertEqual(values[PROP_ASSIGNEE], "")
        self.assertEqual(values[PROP_PRIORITY], "")
        self.assertEqual(values[PROP_LABELS], "")

    def test_format_labels_handles_scalar(self) -> None:
        self.assertEqual(format_labels("solo"), "solo")
        self.assertEqual(format_labels(None), "")
        self.assertEqual(format_labels([]), "")


class CliIntegrationTests(unittest.TestCase):
    def test_read_properties_from_built_cli(self) -> None:
        repo_root = Path(__file__).resolve().parents[3]
        cli = repo_root / "target" / "debug" / "ticketry-meta-cli"
        if not cli.is_file():
            self.skipTest("ticketry-meta-cli not built; run `cargo build -p ticketry-meta-cli`")

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "task-99.task.md"
            path.write_text(SAMPLE_TASK, encoding="utf-8")
            values = read_properties_from_cli(str(path), str(cli))
            assert values is not None
            self.assertEqual(values[PROP_STATUS], "in-progress")
            self.assertEqual(values[PROP_ASSIGNEE], "alice")
            self.assertEqual(values[PROP_PRIORITY], "high")
            self.assertEqual(values[PROP_LABELS], "backend, urgent")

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