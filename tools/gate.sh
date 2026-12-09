#!/bin/sh
# A run of tests in two passes, so that the machine's lock is held only by the tests that need the
# machine to themselves (docs/veredas-plan.md, decisions log, 2026-12-09, "a gate in two passes";
# contract C-300):
#
#   tools/gate.sh --profile no-browser -p leis -p <each package of the member's reach>
#
# The arguments are a selection and nothing else: packages, test binaries, features, a profile of
# the runner's file, cargo's lock flags (the list is the `case` below). Anything else is refused
# before anything runs: a filter of the caller's in any spelling (two filters select what either
# does, so a timed test would run in both passes), a test's name, a run flag (`--no-fail-fast` and
# its kin are the script's to give), another runner's file, a `--` and what follows it. What an
# option names never begins with a dash.
#   1. builds the selection's test executables (`--no-run`), so no lock is held for a build. A build
#      that may compile the database engine is run beforehand behind the engine lock, as ever;
#   2. runs the tests the runner's file (.config/nextest.toml) puts in no test group, with no lock;
#   3. asks the runner which of the selection's tests the file puts in a group (`timed`, `browser`,
#      any other: a test is grouped there because it needs the machine to itself or nearly), and
#      runs them behind /tmp/veredas-suite.lock: one such run at a time on the machine. A selection
#      with no grouped test never asks for the lock; a listing that fails, or that names anything,
#      keeps the locked pass.
# Its exit code is 2 for a refused argument, else the build's if it failed, else the first failing
# pass's, else 0. Every pass there is runs and none stops at its first failure, so a red run
# names every failing test. Run it bare, never piped.
#
# Who changes this script runs the release tool's tests too (`-p leis -p alforge`): a cut runs the
# suite through this file, and `tools/alforge/tests/bundle.rs` holds what it runs, call by call.
set -u
refuse() {
    echo "tools/gate.sh: $1" >&2
    exit 2
}
n=$#
while [ "$n" -gt 0 ]; do
    a=$1
    shift
    n=$((n - 1))
    case "$a" in
        -p | --package | --exclude | --test | --bin | -F | --features | -P | --profile)
            [ "$n" -gt 0 ] || refuse "\`$a\` names nothing"
            v=$1
            shift
            n=$((n - 1))
            case "$v" in
                -*) refuse "\`$a\` names nothing (\`$v\` begins with a dash)" ;;
            esac
            set -- "$@" "$a" "$v"
            ;;
        --package=-* | --exclude=-* | --test=-* | --bin=-* | --features=-* | --profile=-*)
            refuse "\`$a\` names nothing (its value begins with a dash)"
            ;;
        --package=* | --exclude=* | --test=* | --bin=* | --features=* | --profile=*)
            set -- "$@" "$a"
            ;;
        --workspace | --lib | --bins | --tests | --all-targets | --all-features | --no-default-features | --locked | --offline | --frozen)
            set -- "$@" "$a"
            ;;
        *)
            refuse "\`$a\` is no selection: packages, test binaries, features, a profile and cargo's lock flags alone"
            ;;
    esac
done
cargo nextest run "$@" --no-run || exit $?
cargo nextest run "$@" --no-fail-fast --no-tests=pass -E 'group(@global)'
quiet=$?
if grouped=$(cargo nextest list "$@" --message-format oneline -E 'not group(@global)') && [ -z "$grouped" ]; then
    exit "$quiet"
fi
flock /tmp/veredas-suite.lock cargo nextest run "$@" --no-fail-fast --no-tests=pass -E 'not group(@global)'
locked=$?
[ "$quiet" -eq 0 ] || exit "$quiet"
exit "$locked"
