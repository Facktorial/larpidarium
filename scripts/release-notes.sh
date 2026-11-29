#!/usr/bin/env bash
# Prints the CHANGELOG.md section of one version (without its heading), for the GitHub release.
# Usage: scripts/release-notes.sh 0.1.0
set -euo pipefail
version="${1:?usage: release-notes.sh <version>}"
notes="$(awk -v v="$version" '
  /^## / { if (found) exit; if ($0 ~ "^## \\[?" v "\\]?( |$)") { found = 1; next } }
  found { print }
' "$(dirname "$0")/../CHANGELOG.md")"
if [[ -z "${notes//[[:space:]]/}" ]]; then
  echo "CHANGELOG.md has no section for $version" >&2
  exit 1
fi
printf '%s\n' "$notes"
