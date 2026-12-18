#!/bin/sh
# Wrapper script for common.sh using systemd base image.

set -e

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
# Only change into the repository root during local testing when the
# repository marker exists adjacent to this script.
if [ -f "$SCRIPT_DIR/../helpers.sh" ] || [ -f "$SCRIPT_DIR/helpers.sh" ]; then
    cd "$SCRIPT_DIR/../.."
fi

. ./scripts/snapshot_files/common.sh
. ./scripts/helpers.sh

# Configuration
CONTAINERFILE="scripts/snapshot_files/systemd.Containerfile"
RESTART_CMD="systemctl restart shuthost_coordinator"
STOP_CMD="systemctl stop shuthost_coordinator"
SERVICE_STATUS_CMD="systemctl is-active shuthost_host_agent"
BASE_IMAGE="shuthost-systemd"
OUTPUT_DIR="./scripts/snapshot_files/snapshots/systemd"
TARGET_TRIPLE="x86_64-unknown-linux-gnu"
BUILD_FN="build_gnu"

run_snapshot "$@"
