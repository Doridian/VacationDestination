#!/bin/sh
# Builds the browser version (docs/web.md) into web/: the page, its
# start (start.ts), the wasm-bindgen glue and the module. Needs the
# wasm32-unknown-unknown target, the wasm-bindgen CLI of the version the
# crates pin (crates/vacationdestination/Cargo.toml) and the TypeScript
# compiler (npm ci, or $TSC):
#
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version 0.2.130
#   npm ci
#
#   tools/build-web.sh            # release build into web/
#   tools/build-web.sh --debug    # debug build (slow game, quick build)
#   tools/build-web.sh --out DIR  # somewhere else
#
# Then serve the directory over HTTP, e.g.
#   python3 -m http.server -d web 8000
# and open http://localhost:8000/.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/web"
profile=release
while [ $# -gt 0 ]; do
    case "$1" in
        --debug) profile=debug ;;
        --out) out=$2; shift ;;
        *) echo "usage: $0 [--debug] [--out DIR]" >&2; exit 2 ;;
    esac
    shift
done

bindgen=${WASM_BINDGEN:-wasm-bindgen}
if ! command -v "$bindgen" >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/wasm-bindgen" ]; then
    bindgen=$HOME/.cargo/bin/wasm-bindgen
fi
want=$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' "$root/crates/vacationdestination/Cargo.toml")
have=$("$bindgen" --version | cut -d' ' -f2)
if [ "$want" != "$have" ]; then
    echo "wasm-bindgen $have, but the crates need $want: cargo install wasm-bindgen-cli --version $want" >&2
    exit 1
fi

# The TypeScript compiler: build.rs compiles src/web.ts with it too.
tsc=${TSC:-$root/node_modules/.bin/tsc}
if ! command -v "$tsc" >/dev/null 2>&1; then
    echo "no TypeScript compiler ($tsc): run npm ci in $root, or set TSC" >&2
    exit 1
fi
export TSC="$tsc"

flag=
[ "$profile" = release ] && flag=--release
cargo build --manifest-path "$root/Cargo.toml" -p vacationdestination --target wasm32-unknown-unknown $flag

mkdir -p "$out"
rm -rf "$out/snippets"
"$bindgen" --target web --no-typescript --out-dir "$out" --out-name vacationdestination \
    "${CARGO_TARGET_DIR:-$root/target}/wasm32-unknown-unknown/$profile/vacationdestination.wasm"
"$tsc" -p "$root/crates/vacationdestination/web" --outDir "$out"
cp "$root/crates/vacationdestination/web/index.html" "$out/index.html"
echo "built $out: serve it over HTTP (python3 -m http.server -d $out 8000)"
