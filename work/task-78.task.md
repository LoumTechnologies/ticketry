---
id: a61fb961-89ca-4a83-b761-cc0b3c93e9c5
slug: task-78
status: todo
title: Thread Mode Test
created_at: 2026-06-12T21:52:32.240667539Z
updated_at: 2026-06-12T21:56:11.374379293Z
---

## Document Mode Summary

**Decision**: Use Lucia Auth v3 with GitHub OAuth for authentication.

**Implementation plan**:
- DeepSeek builds auth with Lucia Auth v3 (~2 days)
- Fable handles database migration (users table with OAuth fields)
- Target: EOD Thursday

**Rationale**: Building custom email/password auth was rejected due to security review bandwidth constraints. Lucia Auth provides session management and GitHub OAuth out of the box.