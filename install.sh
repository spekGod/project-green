#!/bin/sh
# Installs green, the command-line tool from https://github.com/spekGod/project-green
#
#   curl -fsSL https://github.com/spekGod/project-green/releases/latest/download/install.sh | sh
#
# Settings, all optional:
#   GREEN_INSTALL_DIR   where to put it (default: ~/.local/bin)
#   GREEN_VERSION       a version such as 0.4.1 (default: the latest)
#   GREEN_DOWNLOAD_URL  another place to download the files from
#
# It writes one file, never uses sudo and does not change your shell's settings.
set -eu

die() {
    echo "green was not installed: $1" >&2
    exit 1
}

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$1" -O "$2"
    else
        die "curl or wget is needed"
    fi || die "could not download $1"
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d' ' -f1
}

main() {
    command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 ||
        die "sha256sum or shasum is needed to check the download"
    case $(uname -s) in
        Darwin) os=apple-darwin ;;
        Linux) os=unknown-linux-musl ;;
        *) die "there is no ready-made program for $(uname -s). See https://github.com/spekGod/project-green#install" ;;
    esac
    case $(uname -m) in
        arm64 | aarch64) cpu=aarch64 ;;
        x86_64 | amd64) cpu=x86_64 ;;
        *) die "there is no ready-made program for a $(uname -m) processor" ;;
    esac
    # A shell running under Rosetta calls an Apple silicon Mac x86_64.
    if [ "$os" = apple-darwin ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
        cpu=aarch64
    fi

    releases=https://github.com/spekGod/project-green/releases
    version=${GREEN_VERSION:-latest}
    if [ -n "${GREEN_DOWNLOAD_URL:-}" ]; then
        from=$GREEN_DOWNLOAD_URL
    elif [ "$version" = latest ]; then
        from=$releases/latest/download
    else
        from=$releases/download/v${version#v}
    fi
    dir=${GREEN_INSTALL_DIR:-$HOME/.local/bin}
    file=green-$cpu-$os.tar.gz

    tmp=$(mktemp -d)
    new=
    trap 'rm -rf "$tmp"; [ -z "$new" ] || rm -f "$new"' EXIT
    trap 'exit 1' HUP INT TERM

    echo "Downloading $file"
    fetch "$from/$file" "$tmp/$file"
    fetch "$from/SHA256SUMS" "$tmp/SHA256SUMS"
    want=$(awk -v f="$file" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS")
    [ -n "$want" ] || die "SHA256SUMS does not list $file"
    got=$(sha256 "$tmp/$file")
    [ "$want" = "$got" ] || die "the download is damaged or was changed (its checksum does not match)"

    tar -xzf "$tmp/$file" -C "$tmp" green || die "could not unpack $file"
    now=$("$tmp/green" --version) || die "the program does not run on this computer"

    # Put it in place in one step, so an older copy is never left half replaced.
    mkdir -p "$dir" || die "could not create $dir"
    new=$dir/.green-new-$$
    cp "$tmp/green" "$new" && chmod 755 "$new" && mv -f "$new" "$dir/green" || die "could not write to $dir"

    echo "Installed $now in $dir/green"
    case ":$PATH:" in
        *":$dir:"*)
            found=$(command -v green || true)
            [ "$found" = "$dir/green" ] || echo "Note: typing green runs another copy first: $found"
            ;;
        *)
            echo "To run it by typing green, add this line to your shell's settings (such as ~/.zshrc or ~/.bashrc):"
            echo "  export PATH=\"$dir:\$PATH\""
            ;;
    esac
}

# Last, so that a download cut off halfway does nothing.
main
