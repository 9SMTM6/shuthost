#!/bin/sh
# Wrapper script for common.sh using openrc base image.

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
CONTAINERFILE="scripts/snapshot_files/openrc.Containerfile"
RESTART_CMD="rc-service shuthost_coordinator restart"
STOP_CMD="rc-service shuthost_coordinator stop"
SERVICE_STATUS_CMD="rc-service shuthost_host_agent status"
BASE_IMAGE="shuthost-openrc"
OUTPUT_DIR="./scripts/snapshot_files/snapshots/openrc"
TARGET_TRIPLE="x86_64-unknown-linux-musl"
BUILD_FN="build_musl"

run_snapshot "$@"
