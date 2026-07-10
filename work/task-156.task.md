---
id: e977e0f3-f66a-4406-8c3d-e423d1130af7
slug: task-156
status: todo
title: CommitInfo.body is never populated — body-only ticket references misclassified in `ticketry commits`
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.829233Z
updated_at: 2026-07-10T01:40:49.237026Z
preferred-model: sonnet
---


**Severity: medium. Verdict: CONFIRMED.**

The git format string captures only `%s`; the sole CommitInfo construction
site sets `body: String::new()` despite the doc comment claiming "full
commit message (subject + body)". So `slugs_not_visible_in_subject`'s
body-match branch is dead in production: a commit referencing a slug only in
its body is annotated with ALL slugs (file-only fallback). The unit test
passes a nonempty body production never supplies, so the dead path looks tested.

**Fix:** add `%b`/`%B` to the format string (mind the NUL-delimited parsing)
or delete the field and the dead branch.

**Where:** `crates/ticketry-core/src/git.rs:508-510,551,613`, `crates/ticketry-cli/src/commands/commits.rs:296,505-541,626`.

**Addendum (2026-07-09 review):** related inconsistency — `find_commits_with_gaps`
matches terms against `c.subject` only, while `find_commits_by_terms` greps the
full commit message via `git log --grep`. The two paths disagree about which
commits "mention" a ticket; populating `%b` (above) and matching against the
full message in `find_commits_with_gaps` fixes both in one pass
(`crates/ticketry-core/src/git.rs:412-420`).
