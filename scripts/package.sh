#!/usr/bin/env bash
# Packages one target's release build (feature p6-release):
#   scripts/package.sh TARGET OUT_DIR
# Puts root-cause and root-cause-ssh with the README and licenses in
# root-cause-vVERSION-TARGET.tar.gz (.zip on Windows), writes its SHA-256 to
# a .sha256 file beside it, then unpacks the archive and checks that each
# binary in it starts and prints its version. Run after
# `cargo build --release --target TARGET`.
set -euo pipefail

target=${1:?usage: package.sh TARGET OUT_DIR}
out=${2:?usage: package.sh TARGET OUT_DIR}
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)
name="root-cause-v${version}-${target}"
exe=""
case "$target" in *windows*) exe=".exe" ;; esac

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name" "$out"
for bin in root-cause root-cause-ssh; do
  path="$root/target/$target/release/$bin$exe"
  test -f "$path" || { echo "missing $path: build it first" >&2; exit 1; }
  cp "$path" "$stage/$name/"
done
cp "$root/README.md" "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$stage/$name/"

out=$(cd "$out" && pwd)
case "$target" in
  *windows*)
    archive="$name.zip"
    (cd "$stage" && 7z a -tzip -bso0 "$out/$archive" "$name")
    ;;
  *)
    archive="$name.tar.gz"
    tar -C "$stage" -czf "$out/$archive" "$name"
    ;;
esac
# The binaries as a player gets them: out of the archive.
check="$stage/check"
mkdir -p "$check"
case "$archive" in
  *.zip) (cd "$check" && 7z x -bso0 "$out/$archive") ;;
  *) tar -C "$check" -xzf "$out/$archive" ;;
esac
for bin in root-cause root-cause-ssh; do
  got=$("$check/$name/$bin$exe" --version)
  if [ "$got" != "$bin $version" ]; then
    echo "$bin --version printed '$got', not '$bin $version'" >&2
    exit 1
  fi
  echo "ok: $got, from $archive"
done
(cd "$out" && if command -v sha256sum >/dev/null; then sha256sum "$archive"; else shasum -a 256 "$archive"; fi) > "$out/$archive.sha256"
cat "$out/$archive.sha256"
