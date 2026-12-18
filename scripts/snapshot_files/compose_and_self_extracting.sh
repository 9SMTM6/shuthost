#!/bin/sh
# Snapshot files created during shuthost installation using docker-compose in podman-in-podman (rootful).
# Creates images at different steps and diffs filesystem changes.
# Requires podman.

set -ev

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
# Only change into the repository root during local testing when the
# repository marker exists adjacent to this script.
if [ -f "$SCRIPT_DIR/../helpers.sh" ] || [ -f "$SCRIPT_DIR/helpers.sh" ]; then
  cd "$SCRIPT_DIR/../.."
fi

. ./scripts/snapshot_files/common.sh
. ./scripts/helpers.sh

# Configuration
OUTPUT_DIR="./scripts/snapshot_files/snapshots/compose-and-self-extracting"
BASE_IMAGE="shuthost-compose"
TARGET_TRIPLE="x86_64-unknown-linux-musl"
BUILD_FN="build_musl"

# we need this here for the build of the container in the compose setup
provision_coordinator_binary "$1"

trap cleanup EXIT

# Ensure output directory exists
mkdir -p "$OUTPUT_DIR"

# Build base image with dependencies
podman build -f scripts/snapshot_files/compose.Containerfile -t "$BASE_IMAGE-built" .

podman tag "$BASE_IMAGE-built" "$BASE_IMAGE"

# Run container from base image with privileged for podman-in-podman
podman run -d -t --privileged -v "$(pwd)":/repo --name "temp-$BASE_IMAGE-container" "$BASE_IMAGE-built" sleep infinity

# Copy the instrumented binary (for the container build, thus to release path)
podman cp "./target/$TARGET_TRIPLE/debug/shuthost_coordinator" "temp-$BASE_IMAGE-container":/workspace/target/"$TARGET_TRIPLE"/release/

# Copy config file and modify it
podman cp docs/examples/example_config.toml "temp-$BASE_IMAGE-container":/workspace/coordinator_config/config.toml
exec_with_coverage sed -i 's/# \[server\.tls\]/[server.tls]/' coordinator_config/config.toml
exec_with_coverage chmod 600 coordinator_config/config.toml

# Copy docker-compose file and modify it to build locally
podman cp docs/examples/docker-compose.yaml "temp-$BASE_IMAGE-container":/workspace/docker-compose.yaml
exec_with_coverage sed -i 's|image: ghcr.io/9smtm6/shuthost/shuthost-coordinator:latest|build: .|' docker-compose.yaml
exec_with_coverage sed -i '/build: ./a \    env_file: /repo/scripts/tests/coverage.env' docker-compose.yaml

# Run podman-compose up
exec_with_coverage sh -c "podman compose up -d"

# Wait a bit for the service to start
sleep 5

# Commit to coordinator image
commit_snapshot "$BASE_IMAGE-coordinator-installed"

# Now install the agent in the same container
# This will end up installing the self-extracting-shell agent, since it can't detect an init system in this container.
# No service-status gate here (no init system), but installer failures are propagated
# (previously hidden behind `|| true`) with the output kept for inspection.
agent_log=$(new_capture_log "agent_install-$BASE_IMAGE")
capture_step "$agent_log" "host agent installation failed in $BASE_IMAGE container" \
    "curl -k -fsSL https://localhost:8080/download/host_agent_installer.sh | sh -s https://localhost:8080 &&
     curl -k -fsSLO 'https://localhost:8080/download/host_agent_installer.ps1'; pwsh -ExecutionPolicy Bypass -File ./host_agent_installer.ps1 https://localhost:8080 --init-system=self-extracting-pwsh"
echo "Host agent installed."

# Commit to final installed image
commit_snapshot "$BASE_IMAGE-agent-installed"

# Generate direct control scripts
#  we need to specify the output path, otherwise it'll contain the randomly generated docker hostname
exec_with_coverage sh -c "
    ./shuthost_host_agent_self_extracting generate-direct-control --output /root/shuthost_direct_control &&
    ./shuthost_host_agent_self_extracting.ps1 generate-direct-control --output /root/shuthost_direct_control --type pwsh
"

# Commit to direct control installed image
commit_snapshot "$BASE_IMAGE-direct-control-installed"

# Now install the client in the same container (same strictness as the agent install)
client_log=$(new_capture_log "client_install-$BASE_IMAGE")
capture_step "$client_log" "client installation failed in $BASE_IMAGE container" \
    "curl -k -sSL https://localhost:8080/download/client_installer.sh | sh -s https://localhost:8080 test-client &&
     curl -k -sSLO https://localhost:8080/download/client_installer.ps1; pwsh -ExecutionPolicy Bypass -File ./client_installer.ps1 https://localhost:8080 test-client"

# Best effort: tear the compose stack down so coverage data is flushed.
exec_with_coverage sh -c "echo 'Client installer completed, killing coordinator...' && podman compose down" || true

# Commit to client installed image
commit_snapshot "$BASE_IMAGE-client-installed"

# Clean up the container
podman rm --force -t 1 "temp-$BASE_IMAGE-container" >/dev/null 2>&1

do_diff

# Diff client files
process_diff "$BASE_IMAGE-client-installed" "$BASE_IMAGE-direct-control-installed" "./scripts/snapshot_files/snapshots/client.toml"
