#!/usr/bin/env bash
# Build aodd-hooks for Apple Silicon from the checked-out release tag and attach it (with its SHA-256) to that release.
#   upload-hooks-binary.sh <tag>
# scripts/fetch-hooks-binary.sh downloads it. Other machines build with cargo. Safe to run again: assets are replaced.
set -euo pipefail

TAG="$1"; TARGET=aarch64-apple-darwin; ASSET=aodd-hooks-darwin-arm64
ROOT="$(cd "$(dirname "$0")/.." && pwd)"; cd "$ROOT"
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || { echo "the release binary must be built on an Apple Silicon Mac" >&2; exit 1; }
[ "$(git rev-parse HEAD)" = "$(git rev-parse "refs/tags/$TAG^{commit}")" ] || { echo "check out $TAG first" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "the working tree must be clean" >&2; exit 1; }

TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
# The compiler embeds source paths; keep the builder's home directory out of a public binary.
RUSTFLAGS="--remap-path-prefix=$ROOT=/src --remap-path-prefix=$HOME=/build" \
  cargo build --release --locked --target "$TARGET" --target-dir "$TMP/target" --manifest-path hooks-rs/Cargo.toml
cp "$TMP/target/$TARGET/release/aodd-hooks" "$TMP/$ASSET"
if LC_ALL=C grep -qF "$HOME" "$TMP/$ASSET"; then echo "$ASSET contains $HOME; not uploaded" >&2; exit 1; fi
"$TMP/$ASSET" paths home >/dev/null
(cd "$TMP" && shasum -a 256 "$ASSET" > "$ASSET.sha256" && gh release upload "$TAG" "$ASSET" "$ASSET.sha256" --clobber --repo "$(git -C "$ROOT" remote get-url origin)")
echo "uploaded $ASSET to $TAG"
