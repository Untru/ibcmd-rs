# Public issue self-service

## Why

External contributors cannot update the working organization Project without individual write invitations. Issue #536 needs claim/release/review through comments while retaining owner-only completion and protected repository access.

Issue #1145 removes manual triage as a prerequisite for taking a free issue. Newly added cards can have no Status.

## What changes

- Initialize new issues in Project 1 of 1c-neurofish and allow claims regardless of the free card’s status.

- Trusted issue-comment workflow and a Python standard-library API controller for `/claim`, `/unclaim`, `/review #PR`.
- Serial per-issue queue, durable request receipts, strict caller/issue/PR binding and readback of Assignees, Status and Agent.
- Offline API contract tests and read-only PR checks; setup/runbook for a separate project-scoped credential.
- AGENTS/CONTRIBUTING use confirmed self-service instead of requiring collaborators to edit the board.
