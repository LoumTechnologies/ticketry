---
id: 699cd70d-ddd1-4484-acf0-357e1b42ec8f
slug: task-168
status: todo
title: resolve_ticket_path / resolve_doc_path / resolve_decision_path are three identical copies modulo extension
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.908091Z
updated_at: 2026-07-08T19:23:13.254208Z
preferred-model: sonnet
---

**Severity: cleanup. Finder: reuse.**

Path-resolution policy (absolute vs cwd-relative, dir-vs-file detection,
default_ticket_dir fallback) exists in triplicate; a fix applied to `new`
won't apply to `doc new`/`decision new`, so the three creation commands can
drop files in different places for the same --path argument. Generalize
new.rs's version over the filename/extension.

**Where:** `crates/ticketry-cli/src/commands/new.rs:299`, `doc.rs:232`, `decision.rs:248`.
