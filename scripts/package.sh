#!/usr/bin/env bash
# Pack a built trellis binary into its release archive.
# Usage: scripts/package.sh VERSION TARGET BINARY OUTDIR
#   VERSION  without the v, such as 0.1.0
#   TARGET   the Rust target triple the binary was built for
#   BINARY   the built trellis binary
#   OUTDIR   where to write trellis-vVERSION-TARGET.tar.gz (created if missing)
# The archive holds one folder, trellis-vVERSION-TARGET/, with bin/trellis,
# share/trellis/{trellis.lua,fake-agent.sh,example-init.lua}, LICENSE and
# README.md. Prints {"archive": ..., "sha256": ...}. Exits 1 when an input is
# missing, 2 on usage. Overwrites an archive of the same name.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

main() {
  if [[ $# -ne 4 || ! "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "usage: scripts/package.sh VERSION TARGET BINARY OUTDIR   (VERSION like 0.1.0)" >&2
    exit 2
  fi
  local version=$1 target=$2 binary=$3 outdir=$4
  if [[ ! -x "$binary" ]]; then
    echo "package: $binary is not an executable; build it first with cargo build --release --target $target" >&2
    exit 1
  fi
  local name="trellis-v${version}-${target}" stage
  stage=$(mktemp -d "${TMPDIR:-/tmp}/trellis-package.XXXXXX")
  mkdir -p "$stage/$name/bin" "$stage/$name/share/trellis" "$outdir"
  install -m 0755 "$binary" "$stage/$name/bin/trellis"
  install -m 0644 "$root/rex/trellis.lua" "$root/rex/example-init.lua" "$stage/$name/share/trellis/"
  install -m 0755 "$root/scripts/fake-agent.sh" "$stage/$name/share/trellis/"
  install -m 0644 "$root/LICENSE" "$root/README.md" "$stage/$name/"
  local archive
  archive="$(cd "$outdir" && pwd)/$name.tar.gz"
  tar -C "$stage" -czf "$archive" "$name"
  rm -r "$stage"
  local sha
  sha=$(shasum -a 256 "$archive" | awk '{print $1}')
  printf '{"archive":"%s","sha256":"%s"}\n' "$archive" "$sha"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
