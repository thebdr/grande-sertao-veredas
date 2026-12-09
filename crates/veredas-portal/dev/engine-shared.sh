#!/bin/sh
# The bundled database engine of the locked `libduckdb-sys`, built once on this machine as one
# shared library for development builds (docs/portal-plan.md, "The engine as a shared library in
# development builds"; C-104). A release cut, a clean clone and the Windows VM never use it.
#
#   crates/veredas-portal/dev/engine-shared.sh
#
# Builds the crate's static archive in a build folder of its own, from the repository's lock and
# its development profile (the engine's objects compiled position-independent by the crate's own
# build script), behind the engine lock; links the archive whole into
# `~/.cache/veredas/duckdb-shared/<version>/libduckdb_<version>.so`, its name its absolute path so
# an executable finds it with no variable and no rpath; keeps the bindings that build wrote; drops
# the build folder; and prints the cargo configuration table that makes a development build link
# it. Run again after the lock moves `libduckdb-sys`: portal's `engine` test refuses an engine of
# another version than the lock's.
set -eu

repo=$(cd "$(dirname "$0")/../../.." && pwd)
version=$(awk '$0 == "name = \"libduckdb-sys\"" { getline; gsub(/version = |"/, ""); print; exit }' "$repo/Cargo.lock")
[ -n "$version" ] || { echo "no libduckdb-sys in $repo/Cargo.lock" >&2; exit 1; }
tag=$(echo "$version" | tr . _)
base="${VEREDAS_ENGINE_DIR:-$HOME/.cache/veredas/duckdb-shared}"
dir="$base/$version"
lib="$dir/libduckdb_$tag.so"
build="$dir/build"
mkdir -p "$dir/out"

# Started from the home folder, so no development override above a checkout is read: the static
# build, the crate's build script run as in any build.
(cd "$HOME" && CARGO_BUILD_JOBS=16 flock /tmp/veredas-engine.lock \
    cargo build --manifest-path "$repo/Cargo.toml" -p libduckdb-sys --target-dir "$build")

archive=$(find "$build" -name libduckdb.a -path '*libduckdb-sys*' | head -n 1)
bindings=$(dirname "$archive")/bindgen.rs
[ -f "$archive" ] && [ -f "$bindings" ] || { echo "no archive or bindings under $build" >&2; exit 1; }
cp "$bindings" "$dir/out/bindgen.rs"
g++ -shared -Wl,-soname,"$lib" -o "$lib.new" -Wl,--whole-archive "$archive" -Wl,--no-whole-archive -lpthread -ldl
mv "$lib.new" "$lib"
rm -rf "$build"

cat <<EOF
# The engine as one shared library for development builds (portal's C-104): in a
# .cargo/config.toml above the trees that build for development, never one a release cut reads.
[target.x86_64-unknown-linux-gnu.duckdb]
rustc-link-lib = ["dylib=duckdb_$tag"]
rustc-link-search = ["native=$dir"]
rustc-env = { OUT_DIR = "$dir/out" }
EOF
