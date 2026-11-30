#!/usr/bin/env bash
# Record the upstream outputs of the OpenSpec conformance corpus (PROP-081
# UPSTREAM-RECORDED-NOT-RUN, PROP-082 CORPUS-UPSTREAM-COMPARISON).
#
# A lead step, allowed by the owner on 2026-11-30 (plan node
# POLY-GATE-UPSTREAM-CORPUS). Not part of the product; no test runs it.
# Run it once, after the entries POLY-OPENSPEC-CORPUS-1 and -2 have created
# the case inputs, from the repository root:
#
#   bash campaigns/polyglot-platform-2026-11/research/record-openspec-upstream.sh
#
# It needs `node` and `npm` on PATH. By default it fetches the pinned tool with
# `npm pack` (network). To use an existing installation instead, set
# OPENSPEC_PREFIX to a directory that holds node_modules/.bin/openspec 2.2.0.
#
# Safety: every run of npm and openspec starts with `env -i`, a temporary HOME
# and temporary XDG directories, so nothing outside the scratch directory and
# the corpus is written (an OpenSpec `init` once followed an inherited
# CLAUDE_CONFIG_DIR into a real agent configuration).
set -euo pipefail

TOOL='@fission-ai/openspec'
VERSION='2.2.0'
CORPUS="${CORPUS:-crates/vibe-dialect/tests/corpus/openspec/2.2}"

# case name -> commands, in order, run in a copy of input/ (PROP-082 case facts)
declare -A CASES=(
  [scenario-loss]='openspec archive drop-scenario --yes --json'
  [lost-update]='openspec archive ten-minutes --yes|openspec archive twenty-minutes --yes'
  [validate-green-not-applicable]='openspec validate tune-remember-me --json'
  [rename-then-modify]='openspec archive rename-idle-timeout --yes|openspec archive shorten-session-timeout --yes'
  [rename-and-modify-in-one-change]='openspec archive rename-and-shorten --yes'
  [new-capability]='openspec archive add-notifications --yes'
)
# non-requirement-heading has no upstream/ by its case fact.

[ -d "$CORPUS" ] || { echo "no corpus at $CORPUS; run the POLY-OPENSPEC-CORPUS entries first" >&2; exit 2; }
NODE=$(command -v node) || { echo "node is not on PATH" >&2; exit 2; }
NPM=$(command -v npm) || { echo "npm is not on PATH" >&2; exit 2; }

WORK=$(mktemp -d "${TMPDIR:-/tmp}/openspec-record.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/home" "$WORK/bin"
ln -s "$NODE" "$WORK/bin/node"

hermetic() {  # run a command with an empty environment and a temporary home
  env -i HOME="$WORK/home" USER=record LOGNAME=record SHELL=/bin/bash TERM=dumb \
    LANG=C.UTF-8 LC_ALL=C.UTF-8 TZ=UTC \
    XDG_CONFIG_HOME="$WORK/home/.config" XDG_STATE_HOME="$WORK/home/.local/state" \
    XDG_DATA_HOME="$WORK/home/.local/share" XDG_CACHE_HOME="$WORK/home/.cache" \
    GIT_CONFIG_GLOBAL="$WORK/home/.gitconfig" GIT_CONFIG_NOSYSTEM=1 \
    npm_config_cache="$WORK/npm-cache" npm_config_update_notifier=false npm_config_fund=false \
    OPENSPEC_TELEMETRY=0 DO_NOT_TRACK=1 OPENSPEC_NO_UPDATE_CHECK=1 OPENSPEC_NO_COMPLETIONS=1 \
    OPENSPEC_NO_AUTO_CONFIG=1 NO_COLOR=1 \
    PATH="$PREFIX/node_modules/.bin:$WORK/bin:$(dirname "$NPM"):/usr/bin:/bin" \
    "$@"
}

SHA256_LINE=''
if [ -n "${OPENSPEC_PREFIX:-}" ]; then
  PREFIX=$(cd "$OPENSPEC_PREFIX" && pwd)
else
  PREFIX="$WORK/tool"
  mkdir -p "$PREFIX"
  ( cd "$WORK" && PREFIX="$PREFIX" hermetic "$NPM" pack "$TOOL@$VERSION" --silent >/dev/null )
  TARBALL=$(ls "$WORK"/fission-ai-openspec-"$VERSION".tgz)
  SHA256_LINE="sha256 = \"sha256:$(sha256sum "$TARBALL" | cut -d' ' -f1)\""
  ( cd "$PREFIX" && hermetic "$NPM" install --no-save --ignore-scripts --silent "$TARBALL" >/dev/null )
fi
GOT=$(cd "$WORK" && hermetic openspec --version | tr -d '[:space:]')
[ "$GOT" = "$VERSION" ] || { echo "expected openspec $VERSION, found '$GOT'" >&2; exit 2; }

for case in "${!CASES[@]}"; do
  dir="$CORPUS/$case"
  [ -d "$dir/input" ] || { echo "skip $case: no input/" >&2; continue; }
  [ ! -e "$dir/upstream" ] || { echo "skip $case: upstream/ exists; delete it first to record again" >&2; continue; }
  run="$WORK/run-$case"
  mkdir -p "$run"
  cp -R "$dir/input" "$run/openspec"
  : > "$run/stdout.txt"
  IFS='|' read -r -a commands <<< "${CASES[$case]}"
  joined=''
  for cmd in "${commands[@]}"; do
    # openspec exits non-zero when it refuses; the refusal is the recording.
    ( cd "$run" && hermetic bash -c "$cmd" >> "$run/stdout.txt" 2>/dev/null ) || true
    joined="${joined:+$joined && }$cmd"
  done
  # archive names carry the date; the corpus writes it 0000-00-00 (PROP-082 CORPUS-FOLD-FILES)
  if [ -d "$run/openspec/changes/archive" ]; then
    for a in "$run"/openspec/changes/archive/[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]-*; do
      [ -e "$a" ] || continue
      base=$(basename "$a"); mv "$a" "$(dirname "$a")/0000-00-00-${base:11}"
    done
  fi
  sed -E -i 's/[0-9]{4}-[0-9]{2}-[0-9]{2}-([a-z0-9][a-z0-9-]*)/0000-00-00-\1/g' "$run/stdout.txt"
  # the scratch path differs on every run; the recording names it <project>
  sed -i "s|$run|<project>|g" "$run/stdout.txt"
  # git stores no empty directory (openspec leaves an empty changes/archive/ on a refusal)
  find "$run/openspec" -depth -type d -empty -delete
  mkdir -p "$dir/upstream"
  cp -R "$run/openspec" "$dir/upstream/after"
  cp "$run/stdout.txt" "$dir/upstream/stdout.txt"
  {
    echo "tool = \"$TOOL\""
    echo "version = \"$VERSION\""
    echo "command = \"$joined\""
    echo "recorded_at = \"$(date -u +%Y-%m-%dT%H:%M:%SZ)\""
    [ -z "$SHA256_LINE" ] || echo "$SHA256_LINE"
  } > "$dir/upstream/UPSTREAM.toml"
  echo "recorded $case"
done
