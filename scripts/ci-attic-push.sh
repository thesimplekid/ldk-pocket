#!/usr/bin/env bash
set -euo pipefail

# Push store paths read from stdin to Attic. Used by CI to warm the cache with
# development shells and flake checks. Never publishes release artifacts.
: "${RUNNER_TEMP:?RUNNER_TEMP must be set by CI}"
if [[ -z ${ATTIC_TOKEN:-} ]]; then
    cat >/dev/null
    echo "ATTIC_TOKEN is not set; skipping cache push" >&2
    exit 0
fi

# Keep credentials out of the runner's persistent Attic configuration.
export XDG_CONFIG_HOME
XDG_CONFIG_HOME=$(mktemp -d "$RUNNER_TEMP/ldk-pocket-attic.XXXXXX")
trap 'rm -rf -- "$XDG_CONFIG_HOME"' EXIT

attic login ci https://cache.thesimplekid.dev/ "$ATTIC_TOKEN"
unset ATTIC_TOKEN
attic push ci:tsk --stdin
