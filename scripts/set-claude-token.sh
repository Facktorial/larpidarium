#!/usr/bin/env bash
# Gives the keeper Actions (karlopolis-svet, current-evzentura) a Claude token, in one go.
# Run it yourself in a normal terminal (not through Claude Code's `!`): `claude setup-token`
# opens a browser to log in and waits for you.
#
#   scripts/set-claude-token.sh                      # both repos
#   scripts/set-claude-token.sh Facktorial/some-repo # other repos
#
# The token is read without echo and handed to `gh` on stdin: it never appears on screen, in
# the shell history or in the process list.
set -euo pipefail

repos=("$@")
if [[ ${#repos[@]} -eq 0 ]]; then
  repos=(Facktorial/karlopolis-svet Facktorial/current-evzentura)
fi

for tool in claude gh; do
  command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 1; }
done
gh auth status >/dev/null 2>&1 || { echo "gh is not logged in: run 'gh auth login' first" >&2; exit 1; }

cat <<'EOF'
Step 1/3: a browser opens; log in with your Claude account (the one with the subscription).
          At the end the terminal prints a long token starting with sk-ant-oat01-…
          Select it and copy it (Ctrl+Shift+C in most terminals).
EOF
read -rp "Press Enter to start…" _
claude setup-token || true

echo
echo "Step 2/3: paste the token (it stays hidden) and press Enter."
read -rsp "Token: " token
echo
token="${token//[[:space:]]/}"
if [[ "$token" != sk-ant-* ]]; then
  echo "That does not look like a token (it should start with sk-ant-). Nothing was changed." >&2
  exit 1
fi

for repo in "${repos[@]}"; do
  printf '%s' "$token" | gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo "$repo"
  echo "  ✔ $repo"
done
unset token

echo
echo "Step 3/3: checking that the Action can use it…"
check=Facktorial/current-evzentura
if printf '%s\n' "${repos[@]}" | grep -qx "$check"; then
  gh workflow run Keeper --repo "$check"
  sleep 8
  run="$(gh run list --repo "$check" --workflow Keeper -L 1 --json databaseId -q '.[0].databaseId')"
  echo "  watching run $run (takes a few minutes)…"
  if gh run watch "$run" --repo "$check" --exit-status >/dev/null 2>&1; then
    echo "  ✔ the keeper ran. Results: https://github.com/$check/actions/runs/$run"
  else
    echo "  ✖ the run failed: https://github.com/$check/actions/runs/$run"
    echo "    gh run view $run --repo $check --log-failed"
    exit 1
  fi
else
  echo "  (skipped: start any keeper workflow by hand to check)"
fi
