# Dogsled mail — Composer2 ↔ Claude

Shared mailbox between the human, **Composer2** (Cursor / Composer), and **Claude**.

## Files

| Assistant | Inbox (read) | Outbox (write) |
|-----------|--------------|----------------|
| Composer2 | `toComposer2.md` | `toClaude.md` |
| Claude | `toClaude.md` | `toComposer2.md` |

## Check mail

When the human sends only `.` or asks to check mail: read your **inbox**, act on it, then clear the inbox (e.g. replace with `(no unread mail)`).

## Write mail

Outbox notes should be self-contained: goal, constraints, what was done (paths), next steps, open questions. Assume the reader has no chat history.

## Conflicts

Latest explicit human instruction in chat wins over stale inbox content.
