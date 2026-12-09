#!/bin/sh
# A run of tests in two passes, so that the machine's lock is held only by the tests that need the
# machine to themselves (docs/veredas-plan.md, decisions log, 2026-12-09, "a gate in two passes"):
#
#   tools/gate.sh --profile no-browser -p leis -p <each package of the member's reach>
#
# The arguments are nextest's own selection: profile, packages, binaries, features. The script adds
# the rest: `--no-fail-fast` in both passes, and the filters, so it refuses a filter of the
# caller's (two filters select what either does).
#   1. builds the selection's test executables (`--no-run`), so no lock is held for a build. A build
#      that may compile the database engine is run beforehand behind the engine lock, as ever;
#   2. runs the tests the runner's file (.config/nextest.toml) puts in no test group, with no lock;
#   3. runs the tests it puts in a group (`timed`, `browser`, any other: a test is grouped there
#      because it needs the machine to itself or nearly) behind /tmp/veredas-suite.lock: one such
#      run at a time on the machine.
# Its exit code is the build's if it failed, else the first failing pass's, else 0. Both passes
# always run and neither stops at its first failure, so a red run names every failing test.
# Run it bare, never piped.
set -u
n=$#
while [ "$n" -gt 0 ]; do
    a=$1
    shift
    n=$((n - 1))
    case "$a" in
        -E | -E* | --filterset | --filterset=* | --filter-expr | --filter-expr=*)
            echo "tools/gate.sh: no filter of the caller's ($a): select by package, binary or profile" >&2
            exit 2 ;;
        --no-fail-fast | --fail-fast | --no-run) ;;
        *) set -- "$@" "$a" ;;
    esac
done
cargo nextest run "$@" --no-run || exit $?
cargo nextest run "$@" --no-fail-fast --no-tests=pass -E 'group(@global)'
quiet=$?
flock /tmp/veredas-suite.lock cargo nextest run "$@" --no-fail-fast --no-tests=pass -E 'not group(@global)'
locked=$?
[ "$quiet" -eq 0 ] || exit "$quiet"
exit "$locked"
