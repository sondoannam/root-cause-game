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

## The web build

The `web` job builds the browser version with `scripts/build-web.sh`, serves
it from a subfolder (`/root-cause-game/`, as GitHub Pages serves a project
site) with a plain static server, plays it in the headless-browser smoke
test, and packs it as `root-cause-vX.Y.Z-web.zip`. The site is static files
only (an HTML page, the wasm and its JavaScript glue) and loads from any
folder, so any static host works. It keeps keys, options, runs and summaries
in the browser's own storage.

To put it on GitHub Pages (the proposed host): the zip holds one folder,
`root-cause-vX.Y.Z-web/`, and Pages must serve that folder's contents, so
that `index.html` sits at the site's root. Copy what is inside it into a
branch or folder that Pages serves, or point a Pages workflow's
`actions/upload-pages-artifact` `path` at the unzipped folder. Enabling Pages
and choosing the address are the owner's call.

## Package managers and crates.io

The `packages` job turns the checksums into `root-cause.rb` (a Homebrew
formula: macOS and Linux, arm64 and x86_64) and `root-cause.json` (a Scoop
manifest for Windows) with `scripts/package-managers.py`, and checks them
with `brew style`, `brew audit --strict` and Scoop's JSON schema. Both go
into the draft release; putting them in a tap or a bucket is the owner's
call. Homebrew 6 only loads formulae from taps the user trusts, so the
install line to share is the fully named one, `brew install
OWNER/tap/root-cause`, which trusts that one formula and nothing else in the
tap.

Before the draft is made, `scripts/check-release-files.py` checks that the
release folder holds exactly the expected files (five archives, the web
archive, `SHA256SUMS` with matching sums, the formula and the manifest), in
the `packages` job and again in the job that makes the draft. Each job
checks out the code without keeping git credentials.

Four crates are published, in this order: `root-cause-core`,
`root-cause-ui`, `root-cause` (the terminal game, so
`cargo install root-cause` gives `root-cause`) and `root-cause-ssh`. The web,
sim and gallery crates are not. CI runs `cargo publish --dry-run --workspace`
on every pull request, which packages and builds all four as one set.

## Steps for a release

1. Set `version` under `[workspace.package]` in the root `Cargo.toml`, and
   the `version` of `root-cause-core` and `root-cause-ui` under
   `[workspace.dependencies]` to the same value (a 0.2.0 crate does not meet
   a `0.1.0` requirement). Run `cargo build` so `Cargo.lock` follows, and
   merge that.
2. The owner pushes the tag for that version, `vX.Y.Z` with the version
   from step 1: `git tag vX.Y.Z && git push origin vX.Y.Z`. A test tag first
   (`vX.Y.Z-test.1`) runs everything except the release; delete it after.
3. The owner reads the draft release, edits its notes and publishes it.
   Before publishing: the run that made the draft passed every job; the
   draft has 9 files (five archives, the web zip, `SHA256SUMS`,
   `root-cause.rb`, `root-cause.json`); and the tag still points at the
   commit that run built (`git rev-parse vX.Y.Z^{commit}` matches the run's
   commit).
4. If the owner wants them: the web archive onto a host; `cargo publish --workspace` from the tagged
   commit; the formula into a tap (`homebrew-tap/Formula/`); the manifest
   into a Scoop bucket.
