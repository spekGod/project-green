#!/bin/bash
# Builds and tests the two Mac programs on this Mac, adds them to a draft release and publishes it.
# GitHub often has no Mac free, so .github/workflows/release.yml only builds for Linux and Windows.
#
#   git push origin v0.4.1            the workflow prepares the draft release
#   .github/release-mac.sh v0.4.1     run this from that tag once the draft is there
#
# It needs an Apple silicon Mac with Rosetta, gh, and both Rust targets:
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail
cd "$(dirname "$0")/.."

die() {
    echo "Not published: $1" >&2
    exit 1
}

tag=${1:-}
repo=spekGod/project-green
targets=(aarch64-apple-darwin x86_64-apple-darwin)

[ -n "$tag" ] || die "name the tag, such as v0.4.1"
[ "$(uname -sm)" = "Darwin arm64" ] || die "this needs an Apple silicon Mac"
grep -qx "version = \"${tag#v}\"" Cargo.toml || die "Cargo.toml has another version than $tag"
[ -z "$(git status --porcelain)" ] || die "there are changes that are not committed"
[ "$(git rev-parse HEAD)" = "$(git rev-parse "$tag^{commit}")" ] || die "$tag is not the commit checked out here"
[ "$(gh release view "$tag" --repo "$repo" --json isDraft --jq .isDraft)" = true ] || die "$tag has no draft release"
for target in "${targets[@]}"; do
    rustup target list --installed | grep -qx "$target" || die "run: rustup target add $target"
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/dist"

for target in "${targets[@]}"; do
    cargo test --release --locked --target "$target"
    cargo build --release --locked --target "$target"
    mkdir "$work/$target"
    cp LICENSE "target/$target/release/green" "$work/$target/"
    [ "$("$work/$target/green" --version)" = "green ${tag#v}" ] || die "the $target program has the wrong version"
    "$work/$target/green" build examples/robot.json -o "$work/$target.glb"
    # Without the setting, tar can add hidden Mac files.
    COPYFILE_DISABLE=1 tar -czf "$work/dist/green-$target.tar.gz" -C "$work/$target" green LICENSE
done

# Add the Mac programs to the draft's own files and list all of them in SHA256SUMS.
gh release download "$tag" --repo "$repo" --dir "$work/draft"
(cd "$work/draft" && shasum -a 256 --check SHA256SUMS) || die "the draft's files do not match its checksums"
rm "$work/draft/SHA256SUMS"
cp "$work"/dist/* "$work/draft/"
(cd "$work/draft" && shasum -a 256 -- * >"$work/dist/SHA256SUMS")
cp "$work/dist/SHA256SUMS" "$work/draft/"

GREEN_DOWNLOAD_URL="file://$work/draft" GREEN_INSTALL_DIR="$work/before" sh "$work/draft/install.sh"

gh release upload "$tag" --repo "$repo" --clobber "$work"/dist/*
gh release edit "$tag" --repo "$repo" --draft=false --latest

# The line from the README, into a folder that is thrown away.
curl -fsSL "https://github.com/$repo/releases/latest/download/install.sh" | GREEN_INSTALL_DIR="$work/after" sh
[ "$("$work/after/green" --version)" = "green ${tag#v}" ] || {
    echo "Published, but the install line gives another version" >&2
    exit 1
}
echo "Published $tag"
