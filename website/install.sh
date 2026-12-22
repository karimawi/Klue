#!/bin/sh
# Installs Klue on Linux, for you only, or updates it:
#
#   curl -fsSL https://klue.wkar.im/install.sh | sh
#
# The program goes in ~/.local/opt/klue, `klue` and `klue-cli` in ~/.local/bin, and Klue in
# your app launcher. Nothing needs root. To remove it:
#
#   curl -fsSL https://klue.wkar.im/install.sh | sh -s -- --uninstall
#
# Your lines and settings (~/.local/share/klue) stay either way.
set -eu

repo="https://github.com/karimawi/Klue"
dir="$HOME/.local/opt/klue"
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
entry="$data/applications/klue.desktop"
icon="$data/icons/hicolor/256x256/apps/klue.png"
path_conf="$config/environment.d/60-klue.conf"
ours="# Written by Klue, which keeps it up to date."

say() { printf '%s\n' "$*"; }
fail() { printf 'klue: %s\n' "$*" >&2; exit 1; }

# A link of ours: one to a program of this name.
is_ours() { [ -L "$1" ] && case "$(readlink "$1")" in */klue | */klue-cli) true ;; *) false ;; esac; }
is_written() { [ -f "$1" ] && [ "$(head -n 1 "$1")" = "$ours" ]; }

uninstall() {
    for name in klue klue-cli; do
        if is_ours "$bin/$name"; then rm -f "$bin/$name"; fi
    done
    if is_written "$entry"; then rm -f "$entry" "$icon"; fi
    if is_written "$path_conf"; then rm -f "$path_conf"; fi
    rm -rf "$dir"
    say "Klue is removed. Your lines and settings are still in $data/klue."
}

link() {
    if [ -e "$bin/$1" ] || [ -L "$bin/$1" ]; then
        if ! is_ours "$bin/$1"; then
            say "Left $bin/$1 alone: it isn't Klue's. Klue's is $dir/$1."
            return
        fi
    fi
    ln -sfn "$dir/$1" "$bin/$1"
}

install() {
    case "$(uname -s)" in
    Linux) ;;
    Darwin) fail "this installs Klue on Linux. For macOS, get the .dmg from $repo/releases/latest" ;;
    *) fail "this installs Klue on Linux. Other systems: $repo/releases/latest" ;;
    esac
    case "$(uname -m)" in
    x86_64 | amd64) ;;
    *) fail "there's no Klue for Linux on $(uname -m) yet, only x86_64" ;;
    esac
    command -v curl >/dev/null || fail "curl is needed"
    command -v tar >/dev/null || fail "tar is needed"

    # The newest full release: GitHub sends /latest on to its page, .../tag/v0.8.1.
    latest="$(curl -fsSLo /dev/null -w '%{url_effective}' "$repo/releases/latest")" || fail "couldn't reach GitHub"
    version="${latest##*/v}"
    case "$version" in
    [0-9]*.[0-9]*.[0-9]*) ;;
    *) fail "couldn't tell the newest version from $latest" ;;
    esac

    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT INT TERM
    say "Downloading Klue $version"
    curl -fL --progress-bar -o "$tmp/klue.tar.gz" "$repo/releases/download/v$version/Klue-$version-linux-x64.tar.gz" || fail "the download failed"
    tar -xzf "$tmp/klue.tar.gz" -C "$tmp" || fail "the download is damaged"
    new="$tmp/klue-$version"
    [ -f "$new/klue" ] || fail "the download has no klue program"

    mkdir -p "$dir" "$bin" "${entry%/*}" "${icon%/*}"
    # Each moved into place whole, which a running Klue allows.
    for name in klue klue-cli; do
        [ -f "$new/$name" ] || continue
        cp "$new/$name" "$dir/.$name.new"
        chmod 755 "$dir/.$name.new"
        mv -f "$dir/.$name.new" "$dir/$name"
        link "$name"
    done
    if [ -f "$new/LICENSE" ]; then cp "$new/LICENSE" "$dir/LICENSE"; fi

    if [ ! -e "$entry" ] || is_written "$entry"; then
        cp "$new/klue.png" "$icon"
        {
            say "$ours"
            sed -e "s|^Exec=klue\$|Exec=\"$dir/klue\"\nTryExec=$dir/klue|" -e "s|^Icon=klue\$|Icon=$icon|" "$new/klue.desktop"
        } >"$entry"
    fi

    say "Klue $version is in $dir, and in your app launcher."
    case ":$PATH:" in
    *":$bin:"*) say "In a terminal, klue opens it and klue lines lists your lines." ;;
    *)
        if [ ! -e "$path_conf" ] || is_written "$path_conf"; then
            mkdir -p "${path_conf%/*}"
            printf '%s\nPATH="%s:%s"\n' "$ours" "$bin" '$PATH' >"$path_conf"
        fi
        say "$bin isn't on your PATH yet: sign out and in again, or add it in your shell's settings,"
        say "and klue opens it from a terminal, and klue lines lists your lines."
        ;;
    esac
    if command -v pgrep >/dev/null && pgrep -x klue >/dev/null; then say "Klue is open: quit it from its tray icon and open it again for the new version."; fi
}

case "${1:-}" in
"") install ;;
--uninstall) uninstall ;;
*) fail "unknown option $1 (there's only --uninstall)" ;;
esac
