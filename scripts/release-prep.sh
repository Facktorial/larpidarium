#!/usr/bin/env bash
# Prepares a release: sets the workspace version and turns "## Unreleased" in CHANGELOG.md into
# "## [<version>] - <today>" with a fresh empty Unreleased section above it. Commit, tag and push
# yourself (see docs/releasing.md). Usage: scripts/release-prep.sh 0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
version="${1:?usage: release-prep.sh <version>}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "version must look like 1.2.3" >&2
  exit 1
fi
if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
  echo "tag v$version exists already" >&2
  exit 1
fi
if ! grep -q '^## Unreleased' CHANGELOG.md; then
  echo "CHANGELOG.md has no '## Unreleased' section" >&2
  exit 1
fi
# The workspace version is the first `version = "…"` in [workspace.package].
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
sed -i "s/^## Unreleased$/## Unreleased\n\n## [$version] - $(date +%Y-%m-%d)/" CHANGELOG.md
cargo metadata --format-version 1 >/dev/null # updates Cargo.lock to the new version
scripts/release-notes.sh "$version" >/dev/null
echo "Prepared $version. Next: just ci, then"
echo "  git commit -am \"chore: release $version\" && git tag v$version && git push && git push origin v$version"
