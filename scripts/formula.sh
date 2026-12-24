#!/usr/bin/env bash
# Print the Homebrew formula for a trellis release.
# Usage: scripts/formula.sh VERSION CHECKSUMS
#   VERSION    the release version without the v, such as 0.1.0
#   CHECKSUMS  the release's checksums file: "<sha256>  <archive>" per line, with
#              one archive trellis-vVERSION-<target>.tar.gz for each target below
# Prints the formula on stdout. Exits 1 when an archive is missing from
# CHECKSUMS, 2 on usage. Writes nothing.
set -euo pipefail

readonly REPO="gAmUssA/trellis"
readonly TARGETS=(aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu)

# sha_for TARGET: the checksum of that target's archive, or exit 1.
sha_for() {
  local archive="trellis-v${VERSION}-$1.tar.gz" sha
  sha=$(awk -v a="$archive" '$2 == a || $2 == "*" a { print $1 }' "$CHECKSUMS")
  if [[ ! "$sha" =~ ^[0-9a-f]{64}$ ]]; then
    echo "formula: no sha256 for $archive in $CHECKSUMS; publish every target before writing the formula" >&2
    exit 1
  fi
  printf '%s' "$sha"
}

url_for() {
  printf 'https://github.com/%s/releases/download/v%s/trellis-v%s-%s.tar.gz' "$REPO" "$VERSION" "$VERSION" "$1"
}

main() {
  if [[ $# -ne 2 || ! "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || ! -f "$2" ]]; then
    echo "usage: scripts/formula.sh VERSION CHECKSUMS   (VERSION like 0.1.0, CHECKSUMS an existing file)" >&2
    exit 2
  fi
  VERSION=$1
  CHECKSUMS=$2
  local mac_arm mac_intel linux_arm linux_intel
  mac_arm=$(sha_for "${TARGETS[0]}")
  mac_intel=$(sha_for "${TARGETS[1]}")
  linux_arm=$(sha_for "${TARGETS[2]}")
  linux_intel=$(sha_for "${TARGETS[3]}")
  cat <<EOF
# Written by scripts/formula.sh in ${REPO}; edits here are replaced on release.
class Trellis < Formula
  desc "Terminal board for beans projects that starts and follows coding agents in Rex"
  homepage "https://github.com/${REPO}"
  version "${VERSION}"
  license "MIT"

  on_macos do
    on_arm do
      url "$(url_for aarch64-apple-darwin)"
      sha256 "${mac_arm}"
    end
    on_intel do
      url "$(url_for x86_64-apple-darwin)"
      sha256 "${mac_intel}"
    end
  end

  on_linux do
    on_arm do
      url "$(url_for aarch64-unknown-linux-gnu)"
      sha256 "${linux_arm}"
    end
    on_intel do
      url "$(url_for x86_64-unknown-linux-gnu)"
      sha256 "${linux_intel}"
    end
  end

  def install
    bin.install "bin/trellis"
    pkgshare.install Dir["share/trellis/*"]
  end

  def caveats
    <<~TEXT
      trellis reads projects through beans: brew install --cask hmans/beans/beans
      Starting agents needs Rex (https://www.superlogical.com/rex). To open
      trellis from Rex, add the lines printed by "trellis rex-snippet" to
      ~/.config/rex/init.lua; see https://github.com/${REPO}#open-trellis-from-rex
    TEXT
  end

  test do
    assert_match "trellis #{version}", shell_output("#{bin}/trellis --version")
    assert_path_exists pkgshare/"fake-agent.sh"
    assert_match "share/trellis/?.lua", shell_output("#{bin}/trellis rex-snippet")
  end
end
EOF
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
