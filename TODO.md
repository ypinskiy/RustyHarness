# Fix review findings

- [x] 1. Close the harness-file approval bypass; reject extra built-in schema properties and add denial regression tests.
- [x] 2. Harden secret redaction (Bearer, quoted values, tool arguments/persistence) and add tests.
- [x] 3. Restrict config permissions when provider headers contain credentials; add a permissions test.
- [x] 4. Close symlink confinement gaps in built-in tools and project-file seeding; add tests.
- [x] 5. Terminate complete subprocess trees on timeout/cancellation and close pipes; add process tests where supported.
- [x] 6. Guard undo/session deletion against active runs and prevent stale run saves; add lifecycle tests.
- [x] 7. Fix queued-turn completion/cancellation and frontend event handling; add regression tests.
- [x] 8. Make Git operations workspace-root safe and support untracked diffs; add nested-repo/untracked tests.
- [x] 9. Fix unknown-tool and malformed-argument protocol handling; add loop tests.
- [x] 10. Preserve session approvals across turns; fix manual compaction and context/token accounting.
- [x] 11. Fix SSE buffering, MCP response correlation/cleanup, and startup tool-loading synchronization.
- [x] 12. Fix frontend state preservation/stale panels, turn footers/verification badge, and MCP enabled editing.
- [x] 13. Align output-limit semantics and bound file reads; fix compaction/checkpoint/todo robustness.
- [x] 14. Run formatting, Rust tests/clippy, frontend tests/lint/typecheck/build, and dependency audits (five pre-existing Rust advisories remain).
- [x] 15. Update PLAN.md, README.md, and SETTINGS.md for implemented behavior; leave TODO.md complete for review.
- [x] 16. Close final glob/ask-user redaction gaps and route process cleanup through the platform guard; rerun validation and synchronize docs.
- [ ] 17. Commit and push the reviewed changes to `origin/main`.
- [ ] 18. Clear `TODO.md` after the push and verify a clean working tree.
