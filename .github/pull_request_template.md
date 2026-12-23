## Summary

<!-- What does this change, and why? -->

## Type of change

- [ ] `feat` new feature
- [ ] `fix` bug fix
- [ ] `docs` documentation only
- [ ] `refactor` / `perf` no new behaviour
- [ ] `test`, `build`, `ci`, `chore` or `security`

## Checklist

- [ ] Commit messages are conventional commits.
- [ ] `cargo test --workspace --locked` passes.
- [ ] `npm run check` and `npm test` pass in `frontend/` and `cutroom-mcp/`.
- [ ] `.venv/bin/pre-commit run --all-files` passes, and again with `--hook-stage pre-push`.
- [ ] New behaviour has a test that failed before the change.
- [ ] Interface changes were opened in a browser, at desktop and phone widths.
- [ ] Documentation is updated for any changed setting, route or command.
- [ ] No LAN addresses, passwords, tokens or personal paths are added.

## Related issues

<!-- Closes #123 -->
