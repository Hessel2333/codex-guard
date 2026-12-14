#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname)" != Darwin ]]; then
  echo 'This entry point builds the macOS app.' >&2
  exit 1
fi
mode="${1:-run}"
bundle="$PWD/src-tauri/target/release/bundle/macos/Codex Guard.app"
executable="$bundle/Contents/MacOS/codex-guard"
guard_pid() {
  ps -ax -o pid=,comm= | awk -v exe="$executable" '{
    pid = $1
    sub(/^[[:space:]]*[0-9]+[[:space:]]+/, "")
    if ($0 == exe) print pid
  }'
}
for pid in $(guard_pid); do
  kill -TERM "$pid"
done
if [[ ! -d node_modules ]]; then
  npm ci
fi
npm run tauri build -- --bundles app
case "$mode" in
  --debug) exec lldb -- "$executable" ;;
  run|--verify|--logs|--telemetry) /usr/bin/open -n "$bundle" ;;
  *) echo "usage: $0 [--debug|--verify|--logs|--telemetry]" >&2; exit 2 ;;
esac
case "$mode" in
  --verify)
    sleep 2
    [[ -n "$(guard_pid)" ]] || { echo 'Codex Guard did not stay running.' >&2; exit 1; }
    echo "Running: $bundle" ;;
  --logs) exec /usr/bin/log stream --info --style compact --predicate 'process == "codex-guard"' ;;
  --telemetry) exec /usr/bin/log stream --info --style compact --predicate 'subsystem == "com.codexbootguard.desktop"' ;;
esac
