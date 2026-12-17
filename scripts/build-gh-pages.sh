#!/bin/sh
# GitHub Actions pipeline: Build static demo for GitHub Pages
# This script builds the demo, snapshots the HTML, and infers/copies required assets.
#
# It drives `coordinator demo-service`, which is internal tooling for this script
# and the Playwright suite — not a user-facing server (see its `--help`).
#
# The two are coupled: the document this script snapshots gets its asset URLs from
# the coordinator, which substitutes the `{ base_url }` token at render time. An
# older binary serves those URLs root-relative and does not mount the prefix, so
# the fetches below would come back as the SPA shell. `fetch` detects that and
# fails; change the script and the coordinator in the same release.

set -e

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
# Only change into the repository root during local testing when the
# repository marker exists adjacent to this script.
if [ -f "$SCRIPT_DIR/helpers.sh" ] || [ -f "$SCRIPT_DIR/../helpers.sh" ]; then
    cd "$SCRIPT_DIR/.."
fi

export_dir="target/gh-pages"

port=8091

existing="$(ss -ltnp 2>/dev/null | grep -E ":$port\b" || true)"
if [ -n "$existing" ]; then
    pids="$(printf '%s
' "$existing" | sed -n 's/.*pid=\([0-9][0-9]*\).*/\1/p' | sort -u)"
    echo "Port $port is already in use by the following process(es):" >&2
    printf '%s\n' "$existing" >&2

    for pid in $pids; do
        if ps -p "$pid" >/dev/null 2>&1; then
            echo "Process info for PID $pid:" >&2
            ps -p "$pid" -o pid,comm,args >&2
        fi
    done

    if [ -n "$pids" ]; then
        echo "Ready-to-use kill command:" >&2
        echo "  kill $pids" >&2
    fi

    exit 1
fi

rm -rf "$export_dir"

# Build and run demo service
binary=""
subpath=""
for arg in "$@"; do
    case $arg in
        --provided-binary=*)
            binary="${arg#*=}"
            ;;
        --serve-subpath=*)
            subpath="${arg#*=}"
            ;;
        *)
            echo "Unknown option: $arg"
            exit 1
            ;;
    esac
done

set -v

if [ -z "$binary" ]; then
    cargo build --release --bin shuthost_coordinator
    binary="./target/release/shuthost_coordinator"
fi

echo "$binary"

"$binary" demo-service --port $port "$subpath" >/dev/null 2>&1 &
DEMO_PID=$!

trap 'kill "$DEMO_PID" 2>/dev/null || true' EXIT

sleep 1 # Wait for server to start

# Create output directory
mkdir -p $export_dir

base_url=http://localhost:$port

# Fetch one URL the demo server serves, saving it flat under the export root.
#
# Every request carries the mount: the rendered document references its own assets
# prefixed (the coordinator substitutes the `{ base_url }` token at render time),
# and the demo server serves the app only under that prefix. The saved path drops
# it again, because GitHub Pages strips the project prefix when it resolves those
# same URLs against this artifact.
fetch() {
    path="$1"

    case "$path" in
        "$subpath"/*) rel="${path#"$subpath"/}" ;;
        *)
            echo "error: $path is outside the mounted prefix $subpath" >&2
            exit 1
            ;;
    esac

    mkdir -p "$(dirname "$export_dir/$rel")"

    ctype="$(curl -fsSL "$base_url$path" -o "$export_dir/$rel" -w '%{content_type}')"

    # The demo answers any unmatched path with the SPA shell, so against a binary
    # too old to know about the mount every asset here would silently become that
    # HTML. Fail loudly instead of publishing a site whose scripts do not load.
    case "$rel" in
        *.*)
            case "$ctype" in
                text/html*)
                    echo "error: $path came back as text/html, not an asset ($ctype)" >&2
                    echo "       This binary does not mount the demo at $subpath;" >&2
                    echo "       the export script and the coordinator must change together." >&2
                    exit 1
                    ;;
            esac
            ;;
    esac
}

# Fetch demo SPA HTML
fetch "$subpath/hosts"

# Serve SPA as 404.html so GitHub Pages serves the SPA for all deep-link paths
# (e.g. /hosts, /clients, /docs) that are handled by the client-side router.
root_html="$export_dir/404.html"

mv "$export_dir/hosts" "$root_html"

# Infer and fetch the assets the document references. They already carry the
# mount, so there is nothing to rewrite: what the browser will request is what we
# fetch, and Pages will serve it at the same prefixed URL.
grep -Eo '(src|href)="(/[^"]*)"' "$root_html" | \
    sed -E 's/^(src|href)="//;s/"$//' | \
    while read asset; do
        # Only fetch actual static files (have a file extension); skip bare SPA routes
        case "$asset" in
            *.*) ;;
            *) continue;;
        esac
        fetch "$asset"
    done

# Fetch dynamically loaded API data (not discoverable via HTML attribute scraping)
echo "Fetching API data..."

fetch "$subpath/api/dependency-data.json"

# Fetch service worker script explicitly (not in HTML as a src/href attribute).
echo "Fetching service worker..."
fetch "$subpath/sw.js"

# Fetch downloadable files (installers, scripts, binaries)
echo "Fetching downloadable files..."

agent_dir="$export_dir/download/host_agent"
mkdir -p $agent_dir

# Installers and scripts
fetch "$subpath/download/host_agent_installer.sh"
fetch "$subpath/download/host_agent_installer.ps1"
fetch "$subpath/download/client_installer.sh"
fetch "$subpath/download/client_installer.ps1"
fetch "$subpath/download/shuthost_client.sh"
fetch "$subpath/download/shuthost_client.ps1"

# Function to fetch agent binaries with proper error handling
fetch_agent() {
    path="$1"
    mkdir -p "$(dirname "$agent_dir/$path")"
    tmpfile="$agent_dir/$path.tmp"

    # `-f` turns the 404 of a non-embedded agent into a skip. A 200 that is the
    # SPA shell means this binary does not know the mount; saving that as an
    # executable would be worse than reporting the agent as missing.
    ctype="$(curl -fsSL "$base_url$subpath/download/host_agent/$path" \
        -o "$tmpfile" -w '%{content_type}')" || {
        rm -f "$tmpfile"
        echo "$path agent not available"
        return
    }
    case "$ctype" in
        text/html*)
            rm -f "$tmpfile"
            echo "$path agent not available (came back as the SPA shell)"
            return
            ;;
    esac
    mv "$tmpfile" "$agent_dir/$path"
}

# Host agent binaries (only fetch if they exist)
fetch_agent "macos/aarch64"
fetch_agent "macos/x86_64"
fetch_agent "linux-musl/x86_64"
fetch_agent "linux-musl/aarch64"
fetch_agent "windows/x86_64"
fetch_agent "windows/aarch64"

echo "Static demo prepared in $export_dir. Ready for GitHub Pages deployment."
