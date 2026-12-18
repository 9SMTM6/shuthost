#!/bin/sh

# Common functions for snapshot scripts

# Directory holding captured installer output for post-mortem inspection.
LOG_DIR="./target/snapshot_logs"

exec_with_coverage() {
    podman exec --env-file scripts/tests/coverage.env -w /workspace "temp-$BASE_IMAGE-container" "$@"
}

commit_snapshot() {
    podman commit "temp-$BASE_IMAGE-container" "$1"
}

# Truncates (or creates) a capture log and prints its path.
# Usage: log_file=$(new_capture_log "agent_install-$BASE_IMAGE")
new_capture_log() {
    mkdir -p "$LOG_DIR"
    log_file="$LOG_DIR/$1.log"
    : > "$log_file"
    echo "$log_file"
}

# Runs a command in the snapshot container, appending its combined output to
# `$log_file`, and aborts the whole run (dumping the log) on non-zero exit.
# Usage: capture_step <log_file> <failure-description> <command>
capture_step() {
    log_file="$1"
    description="$2"
    cmd="$3"
    if ! exec_with_coverage sh -c "$cmd" >> "$log_file" 2>&1; then
        echo "ERROR: $description. Captured output in $log_file:" >&2
        cat "$log_file" >&2
        exit 1
    fi
}

# Provides the coordinator binary the Containerfiles expect: either copy the
# given path into the target triple's debug dir, or build it via $BUILD_FN.
# Expects TARGET_TRIPLE and BUILD_FN to be set by the wrapper.
# Usage: provision_coordinator_binary [binary_path]
provision_coordinator_binary() {
    if [ -n "${1:-}" ]; then
        directory="./target/$TARGET_TRIPLE/debug"
        mkdir -p "$directory"
        cp "$1" "$directory/shuthost_coordinator"
    else
        "$BUILD_FN"
    fi
}

# Full snapshot run for init-system fixtures: provision, snapshot, diff.
# Usage: run_snapshot [binary_path]
run_snapshot() {
    provision_coordinator_binary "${1:-}"
    trap cleanup EXIT
    do_snapshot
    do_diff
}

# Use with trap cleanup EXIT
cleanup() {
    echo "Cleaning up..."
    podman rm --force -t 1 "temp-$BASE_IMAGE-container" >/dev/null 2>&1 || true
    # don't delete the built image to speed up repeated runs
    podman rmi "$BASE_IMAGE" "$BASE_IMAGE-coordinator-installed" "$BASE_IMAGE-agent-installed" "$BASE_IMAGE-direct-control-installed" "$BASE_IMAGE-client-installed" >/dev/null 2>&1 || true
}

do_snapshot() {
    # Expects CONTAINERFILE, RESTART_CMD, STOP_CMD, SERVICE_STATUS_CMD, BASE_IMAGE,
    # OUTPUT_DIR to be set by the caller

    # Ensure output directory exists
    mkdir -p "$OUTPUT_DIR"

    # Build the base image from Containerfile
    podman build -f "$CONTAINERFILE" -t "$BASE_IMAGE-built" .

    podman run -d -t --rm --privileged -v "$(pwd)":/repo --name "temp-$BASE_IMAGE-container" "$BASE_IMAGE-built" sleep infinity
    commit_snapshot "$BASE_IMAGE"

    # Wait for systemd/D-Bus to be ready (systemd images only)
    if [ "$BASE_IMAGE" = "shuthost-systemd" ]; then
        echo "Waiting for systemd D-Bus socket..."
        for i in $(seq 1 30); do
            if podman exec "temp-$BASE_IMAGE-container" test -S /run/dbus/system_bus_socket 2>/dev/null; then
                echo "Systemd ready after ${i}s"
                break
            fi
            sleep 1
        done
    fi

    # Install the coordinator
    exec_with_coverage //workspace/shuthost_coordinator install root

    # Set environment for the service
    if [ "$BASE_IMAGE" = "shuthost-systemd" ]; then
        exec_with_coverage sed -i '/\[Service\]/a Environment=LLVM_PROFILE_FILE=/repo/target/shuthost-%p-%16m.profraw' /etc/systemd/system/shuthost_coordinator.service
    elif [ "$BASE_IMAGE" = "shuthost-openrc" ]; then
        exec_with_coverage sed -i '2a export LLVM_PROFILE_FILE=/repo/target/shuthost-%p-%16m.profraw' /etc/init.d/shuthost_coordinator
    fi

    # Enable TLS in the config
    exec_with_coverage sed -i 's/# \[server\.tls\]/[server.tls]/' /home/root/.config/shuthost_coordinator/config.toml

    # Reload systemd if modified
    if [ "$BASE_IMAGE" = "shuthost-systemd" ]; then
        exec_with_coverage systemctl daemon-reload
    fi

    # Restart the service if restart_cmd provided
    if [ -n "$RESTART_CMD" ]; then
        exec_with_coverage sh -c "$RESTART_CMD" || true
        sleep 2
    fi

    # Commit to coordinator installed image
    commit_snapshot "$BASE_IMAGE-coordinator-installed"

    # Now install the agent in the same container.
    # Propagates exit codes and requires the service
    # to report active (via the wrapper's SERVICE_STATUS_CMD) before committing.
    : "${SERVICE_STATUS_CMD:?wrapper must set SERVICE_STATUS_CMD}"
    agent_log=$(new_capture_log "agent_install-$BASE_IMAGE")
    capture_step "$agent_log" "host agent installation failed in $BASE_IMAGE container" \
        "curl -k -fsSL https://localhost:8080/download/host_agent_installer.sh | sh -s https://localhost:8080"
    capture_step "$agent_log" "host agent service is not running after installation ($SERVICE_STATUS_CMD failed in $BASE_IMAGE container)" \
        "$SERVICE_STATUS_CMD"
    echo "Host agent installed and running."

    # Kill the coordinator to flush coverage data (best effort).
    exec_with_coverage sh -c "$STOP_CMD" || true

    # Commit to agent installed image
    commit_snapshot "$BASE_IMAGE-agent-installed"

    # Generate direct control script
    #  we need to specify the output path, otherwise it'll contain the randomly generated docker hostname
    exec_with_coverage shuthost_host_agent generate-direct-control --output /root/shuthost_direct_control

    # Commit to final installed image
    commit_snapshot "$BASE_IMAGE-direct-control-installed"

    # Clean up the container
    podman rm --force -t 1 "temp-$BASE_IMAGE-container" >/dev/null 2>&1
}

# Get diff output
process_diff() {
    image="$1"
    base_image="$2"
    output_file="$3"
    temp_file=$(mktemp)

    # Get diff plain text and extract added paths
    podman image diff "$image" "$base_image" | grep '^A' | sed 's/^A //' | sort > "$temp_file"

    # Mount temp file and get metadata
    podman run --rm -v "$temp_file":/tmp/paths:ro --entrypoint /bin/sh "$image" -c "
        while read -r path; do
            case \"\$path\" in /run/*|/var/run/*|/var/cache/*|/tmp/*|/root/.cache/*|/var/log/journal/*|/*/.updated|*.profraw) continue ;; esac
            if [ -f \"\$path\" ]; then
                perms=\$(stat -c '%a' \"\$path\")
                ftype=\$(file -b \"\$path\" | cut -d, -f1)
                # Handle known SQLite files that may appear empty
                case \"\$path\" in
                    */shuthost.db-wal)
                        if [ \"\$ftype\" = \"empty\" ]; then
                            ftype=\"SQLite Write-Ahead Log\"
                        fi
                        ;;
                    */shuthost.db-shm)
                        if [ \"\$ftype\" = \"empty\" ]; then
                            ftype=\"SQLite Write-Ahead Log shared memory\"
                        fi
                        ;;
                esac
                echo '[[files]]'
                echo \"path = \\\"\$path\\\"\"
                echo \"perms = \\\"\$perms\\\"\"
                echo \"type = \\\"\$ftype\\\"\"
                echo ''
            fi
        done < /tmp/paths
    " > "$output_file"

    rm "$temp_file"
}

do_diff() {
    echo "Diffing filesystem changes..."
    process_diff "$BASE_IMAGE-coordinator-installed" "$BASE_IMAGE" "$OUTPUT_DIR/coordinator.toml"
    process_diff "$BASE_IMAGE-agent-installed" "$BASE_IMAGE-coordinator-installed" "$OUTPUT_DIR/agent.toml"
    process_diff "$BASE_IMAGE-direct-control-installed" "$BASE_IMAGE-agent-installed" "$OUTPUT_DIR/direct_control.toml"
    echo "Cleaned file lists with permissions and types saved to $OUTPUT_DIR/"
}
