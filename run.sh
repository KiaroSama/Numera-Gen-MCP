#!/usr/bin/env sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BIN="$ROOT/bin/Numera-Gen"
if [ ! -x "$BIN" ]; then
    printf '%s\n' "Numera Gen launcher failed: executable not found at $BIN" >&2
    exit 1
fi
if [ -z "${NUMERA_PROJECT_ROOT+x}" ] || [ -z "$NUMERA_PROJECT_ROOT" ]; then
    NUMERA_PROJECT_ROOT="$ROOT"
    export NUMERA_PROJECT_ROOT
fi

if [ "$#" -eq 0 ]; then
    exec "$BIN" studio --open
fi

case "$1" in
    studio)
        shift
        has_open=0
        for arg in "$@"; do
            case "$arg" in
                --open|--no-open|--no-browser) has_open=1 ;;
            esac
        done
        if [ "$has_open" -eq 1 ]; then
            exec "$BIN" studio "$@"
        else
            exec "$BIN" studio --open "$@"
        fi
        ;;
    bridge|http|call|readiness|diagnose|menu|register|setup|protect-secret|identity|bounded|cloudflare-relay|usage|gif|gflow|--version|version|--logo|--help|help)
        exec "$BIN" "$@"
        ;;
    *)
        has_open=0
        for arg in "$@"; do
            case "$arg" in
                --open|--no-open|--no-browser) has_open=1 ;;
            esac
        done
        if [ "$has_open" -eq 1 ]; then
            exec "$BIN" studio "$@"
        else
            exec "$BIN" studio --open "$@"
        fi
        ;;
esac
