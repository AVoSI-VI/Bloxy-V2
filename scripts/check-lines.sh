#!/usr/bin/env bash
# Fail at 1000 lines (E) and warn at 500 (W).
# refactor.md, EXTMPLT.md, Cargo.lock and target/ are skipped.
set -euo pipefail

fail=0
shopt -s nullglob globstar

scan() {
  local root="$1" file lines base
  [[ -d "$root" ]] || return 0
  for file in "$root"/**/*; do
    [[ -f "$file" ]] || continue
    case "$file" in
      *.rs|*.ts|*.tsx|*.js|*.jsx|*.py|*.go|*.css|*.html|*.sql|*.cql|*.sh|*.yml|*.yaml|*.toml|*.md) ;;
      *) continue ;;
    esac
    case "$file" in
      target/*|*/target/*|node_modules/*|*/node_modules/*|vendor/*|*/vendor/*|dist/*|*/dist/*) continue ;;
    esac
    base="${file##*/}"
    [[ "$base" == "PLAN.md" || "$base" == "refactor.md" || "$base" == "EXTMPLT.md" || "$base" == "Cargo.lock" || "$base" == "package-lock.json" ]] && continue
    lines=$(wc -l < "$file")
    lines="${lines//[[:space:]]/}"
    if (( lines >= 1000 )); then
      printf 'E|%s|%s\n' "$file" "$lines"
      fail=1
    elif (( lines >= 500 )); then
      printf 'W|%s|%s\n' "$file" "$lines"
    fi
  done
}

scan src
scan scripts
scan docs
scan history
scan .github
scan tools

exit "$fail"
