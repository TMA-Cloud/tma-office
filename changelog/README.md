# Release Notes

What changed in each version, for the people who use or run TMA Office. `X.Y.Z.md` holds the notes of one version, and
the Release workflow publishes that file on the
[release's page](https://github.com/TMA-Cloud/tma-office/releases). The format is that of
[TMA Cloud's notes](https://github.com/TMA-Cloud/TMA/blob/main/changelog/README.md).

`Cargo.toml` always names the next version, the one being worked on. A release needs no commit of its own: its notes and
its version are there already.

## With Every Change

Add a line to the file of the version in `Cargo.toml`, in the same commit. The commit hook and CI refuse a change to
`apps/`, `crates/`, `editors/`, the `Dockerfile` or the downloads without one. When users never notice the change (tests,
a refactor, a fix to something never released), write `Changelog: none` on a line of its own in the commit message
instead.

```markdown
# 1.0.0

> One sentence on what to do when upgrading.

## Changed

- **Breaking:** Need TMA Cloud 5.0.0 or newer

## Fixed

- Keep the size of a text box while typing in it
```

- **Groups** come in this order: Changed, Added, Removed, Fixed. Leave out one with nothing in it.
- **One line per entry**, however long. Start with a verb, as in a commit subject: "Add", "Fix".
- Say what is different for the reader. Changes that belong together are one entry, so extend a line that is already
  there, and correct one a later commit makes wrong.
- Mark what needs action when upgrading as `**Breaking:**`. The line starting with `>` is optional and says what to do.
- No filler such as "improved", "enhanced" or "better".

## After a Release

The next commit is "Bump workspace version". Until it is there, the hook and CI refuse any other change to the app. It
does all of this at once:

1. Raise `version` in `Cargo.toml` to the next patch, and run `cargo update --workspace` here and in each editor's folder,
   as every `Cargo.lock` names it.
2. Create the next version's file, holding only its `# X.Y.Z` line. `cargo xtask changelog` fails without it.
3. Move lines written while the release was being built into that file: their change is not in it.
   `git diff vX.Y.Z -- changelog/X.Y.Z.md` shows them, with the released version.

A change that makes the release a minor or major one renames the file, changes its `# X.Y.Z` line and raises the
version, in its own commit.
