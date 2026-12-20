#!/bin/sh
set -eu

REPOSITORY="sudotea/typserif-mcp"
PROGRAM="typserif-mcp"
VERSION="${TYPSERIF_MCP_VERSION:-latest}"
INSTALL_DIR="${TYPSERIF_MCP_DIR:-$HOME/.local/bin}"

stop() {
    printf 'Error: %s\n' "$1" >&2
    exit 1
}

has() {
    command -v "$1" >/dev/null 2>&1
}

release_address() {
    if [ -n "${TYPSERIF_MCP_DOWNLOADS:-}" ]; then
        printf '%s' "$TYPSERIF_MCP_DOWNLOADS"
    elif [ "$VERSION" = "latest" ]; then
        printf 'https://github.com/%s/releases/latest/download' "$REPOSITORY"
    else
        printf 'https://github.com/%s/releases/download/v%s' "$REPOSITORY" "${VERSION#v}"
    fi
}

target() {
    case "$(uname -m)" in
        x86_64 | amd64) architecture="x86_64" ;;
        arm64 | aarch64) architecture="aarch64" ;;
        *) stop "There is no ready-made version for $(uname -m). Build it with cargo, see https://github.com/$REPOSITORY" ;;
    esac
    case "$(uname -s)" in
        Linux) printf '%s-unknown-linux-musl' "$architecture" ;;
        Darwin) printf '%s-apple-darwin' "$architecture" ;;
        *) stop "This script is for Linux and macOS. On Windows, download the ZIP file from https://github.com/$REPOSITORY/releases" ;;
    esac
}

download() {
    if has curl; then
        curl --fail --silent --show-error --location --output "$2" "$1"
    elif has wget; then
        wget --quiet --output-document "$2" "$1"
    else
        stop "curl or wget is needed"
    fi || stop "$1 could not be downloaded"
}

checksum() {
    if has sha256sum; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif has shasum; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    else
        stop "sha256sum or shasum is needed to check the download"
    fi
}

main() {
    archive="$PROGRAM-$(target).tar.gz"
    address="$(release_address)"
    folder="$(mktemp -d)"
    trap 'rm -rf "$folder"' EXIT
    trap 'exit 1' HUP INT TERM

    printf 'Downloading %s\n' "$archive"
    download "$address/$archive" "$folder/$archive"
    download "$address/$archive.sha256" "$folder/$archive.sha256"
    expected="$(cut -d ' ' -f 1 "$folder/$archive.sha256")"
    if [ -z "$expected" ] || [ "$(checksum "$folder/$archive")" != "$expected" ]; then
        stop "The download does not match its checksum, so nothing was installed"
    fi

    tar -xzf "$folder/$archive" -C "$folder" "$PROGRAM" || stop "The download could not be unpacked"
    chmod 755 "$folder/$PROGRAM"
    installed="$("$folder/$PROGRAM" --version)" || stop "The program does not run on this computer"
    mkdir -p "$INSTALL_DIR" || stop "$INSTALL_DIR could not be created"
    cp "$folder/$PROGRAM" "$INSTALL_DIR/$PROGRAM.new" || stop "$INSTALL_DIR cannot be written to"
    mv -f "$INSTALL_DIR/$PROGRAM.new" "$INSTALL_DIR/$PROGRAM" || stop "$INSTALL_DIR/$PROGRAM cannot be replaced"

    printf 'Installed %s in %s\n\n' "$installed" "$INSTALL_DIR"
    case ":$PATH:" in
        *":$INSTALL_DIR:"*) command_name="$PROGRAM" ;;
        *)
            command_name="$INSTALL_DIR/$PROGRAM"
            printf '%s is not in your PATH, so use the full path in your AI app too.\n\n' "$INSTALL_DIR"
            ;;
    esac
    printf 'Connect it to your Typserif server:\n\n  %s login typst.example.com\n' "$command_name"
}

main
