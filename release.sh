#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname -- "$0")"
dry=false
if [[ ${1-} == --dry-run ]]; then dry=true; shift; fi
if (( $# > 1 )) || [[ ${1-} == -* ]]; then
    echo 'Usage: ./release.sh [--dry-run] [REF]' >&2
    exit 2
fi
commit=$(git rev-parse --verify --end-of-options "${1:-HEAD}^{commit}")
version=$(git show "$commit:Cargo.toml" | python3 -c 'import sys,tomllib; print(tomllib.load(sys.stdin.buffer)["package"]["version"])')
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo 'Expected X.Y.Z' >&2; exit 1; }
tag="refs/tags/v$version"
remote=$(git remote get-url --push --all origin)
case "$remote" in
    https://github.com/goker8900/Volna.git|git@github.com:goker8900/Volna.git) ;;
    *) echo 'Unexpected push destination' >&2; exit 1 ;;
esac
printf '%s -> %s main + %s\n' "$commit" "$remote" "$tag"
if "$dry"; then exit 0; fi
git cat-file -e "$commit:.github/workflows/windows.yml"
existing=$(git ls-remote --refs "$remote" "$tag")
[[ -z $existing ]] || { echo 'Tag already exists' >&2; exit 1; }
git push --atomic --no-follow-tags origin "$commit:refs/heads/main" "$commit:$tag"
