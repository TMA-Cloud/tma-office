# Contributing

Thanks for helping. The rules for code in this repository, for people and AI agents alike, are in
[AGENTS.md](AGENTS.md): read it before your first change. In short:

- Build and test with `cargo xtask ci`; see [README.md](README.md) for building from source.
- Turn on the git hooks once per clone with `git config core.hooksPath .githooks`.
- Add a line to the release notes in the same commit; see [changelog/README.md](changelog/README.md).
- Keep each commit to one change, with a message in git's own style and a sign-off (`git commit -s`). AI tools are not
  listed as co-authors.
- Try a change people can see in the pages, and attach screenshots of it to the pull request.
- Report security problems privately; see [SECURITY.md](SECURITY.md).
