#!/bin/sh
# Check that music-app compiles for Windows and macOS from Linux (spec: "I check that they
# compile; the person runs them"). Rust's own code needs no extra tools; the C code inside `ring`
# (the backend's HTTPS) does, so Zig (from PyPI's `ziglang`, kept under target/) stands in as the
# C compiler. A check never links, so Windows can use Zig's MinGW headers.
#
#   app/cross-check.sh
set -eu
cd "$(dirname "$0")/.."
tools="$PWD/target/cross-tools"
if [ ! -x "$tools/venv/bin/python" ]; then
  python3 -m venv "$tools/venv"
  "$tools/venv/bin/pip" install -q ziglang
fi
zig="$tools/venv/bin/python -m ziglang"
mkdir -p "$tools/bin"
# cc-rs passes --target=<rust triple>, which zig doesn't read: drop it and name zig's own target.
cc_wrapper() {
  cat > "$tools/bin/$1" <<EOF
#!/bin/sh
for arg; do shift; case "\$arg" in --target=*) ;; *) set -- "\$@" "\$arg" ;; esac; done
exec $zig cc -target $2 "\$@"
EOF
  chmod +x "$tools/bin/$1"
}
cc_wrapper cc-windows x86_64-windows-gnu
cc_wrapper cc-macos aarch64-macos
printf '#!/bin/sh\nexec %s lib "$@"\n' "$zig" > "$tools/bin/lib-windows"
printf '#!/bin/sh\nexec %s ar "$@"\n' "$zig" > "$tools/bin/ar"
chmod +x "$tools/bin/lib-windows" "$tools/bin/ar"

export CC_x86_64_pc_windows_msvc="$tools/bin/cc-windows" AR_x86_64_pc_windows_msvc="$tools/bin/lib-windows"
export CC_aarch64_apple_darwin="$tools/bin/cc-macos" AR_aarch64_apple_darwin="$tools/bin/ar"
for target in x86_64-pc-windows-msvc aarch64-apple-darwin; do
  echo "== $target"
  cargo check --release -p music-app --target "$target"
done
