# Releasing

How a version of Root Cause reaches players (feature p6-release). Pushing a
tag, publishing a release and any package or hosting step are the owner's
calls; agents prepare them and stop.

## What the workflow does

`.github/workflows/release.yml` builds `root-cause` and `root-cause-ssh` for:

| Target | Runner |
| --- | --- |
| `x86_64-unknown-linux-gnu` | ubuntu-22.04 |
| `aarch64-unknown-linux-gnu` | ubuntu-22.04-arm |
| `aarch64-apple-darwin` | macos-latest |
| `x86_64-apple-darwin` | macos-latest (cross-built, run under Rosetta) |
| `x86_64-pc-windows-msvc` | windows-latest |

`scripts/package.sh` puts both binaries, the README and both license files
in `root-cause-vX.Y.Z-TARGET.tar.gz` (`.zip` on Windows), writes the
archive's SHA-256, then unpacks it and checks that each binary in it prints
`NAME X.Y.Z` for `--version`.

- **Dry run**: on a pull request that changes the workflow or the scripts,
  by hand (Run workflow, even on a tag), or on a test tag such as
  `v0.1.0-test.1`. It builds and checks every archive and keeps them as
  workflow artifacts; no release is made.
- **Tag `vX.Y.Z`**: the same builds, a check that the tag matches the
  workspace version, then a draft GitHub Release with every archive and one
  `SHA256SUMS` file. A draft is visible only to people with write access
  until it is published.

## Steps for a release

1. Set `version` in the root `Cargo.toml`, run `cargo build` so `Cargo.lock`
   follows, and merge that.
2. The owner pushes the tag for that version, `vX.Y.Z` with the version
   from step 1: `git tag vX.Y.Z && git push origin vX.Y.Z`. A test tag first
   (`vX.Y.Z-test.1`) runs everything except the release; delete it after.
3. The owner reads the draft release, edits its notes and publishes it.
