#!/bin/sh
# Installs Rhyst: one file, usable from any folder.
#   curl -fsSL https://raw.githubusercontent.com/rhyelt/Rhyst/main/install.sh | sh
# It goes to /usr/local/bin (asking for sudo if that folder is not yours), or to ~/.local/bin when there is no sudo.
set -e
repo="rhyelt/Rhyst"
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64|Linux-amd64) file="rhyst-linux-x86_64" ;;
    *) echo "Rhyst has a Linux x86_64 and a Windows x86_64 build. This is $(uname -s) $(uname -m)." >&2; exit 1 ;;
esac
url="${RHYST_URL:-https://github.com/$repo/releases/latest/download/$file}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "downloading $url"
if command -v curl >/dev/null 2>&1; then curl -fsSL "$url" -o "$tmp/rhyst"; else wget -qO "$tmp/rhyst" "$url"; fi
chmod +x "$tmp/rhyst"
"$tmp/rhyst" version >/dev/null
dest="${RHYST_PREFIX:-/usr/local/bin}"
if [ -w "$dest" ] || { [ ! -e "$dest" ] && mkdir -p "$dest" 2>/dev/null; }; then
    install -m 755 "$tmp/rhyst" "$dest/rhyst"
elif command -v sudo >/dev/null 2>&1 && [ -z "$RHYST_PREFIX" ]; then
    echo "$dest is not yours: asking sudo to put rhyst there"
    sudo install -m 755 "$tmp/rhyst" "$dest/rhyst"
else
    dest="$HOME/.local/bin"
    mkdir -p "$dest"
    install -m 755 "$tmp/rhyst" "$dest/rhyst"
    case ":$PATH:" in *":$dest:"*) ;; *) echo "add this to your shell profile so it works everywhere:  export PATH=\"$dest:\$PATH\"" ;; esac
fi
"$dest/rhyst" setup >/dev/null
echo "installed $dest/rhyst ($("$dest/rhyst" version))"
