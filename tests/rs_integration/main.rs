//! Uses the single integration test approach.
//!
//! This improves parallelism when running the tests, and reduces the number of binaries that have to be built (and linked)
#![expect(
    clippy::tests_outside_test_module,
    reason = "This is the integration test binary, so it's expected that tests are outside of a test module"
)]
#![expect(clippy::shadow_unrelated, reason = "This is a common pattern in tests")]
#![expect(clippy::indexing_slicing, reason = "This is not problematic in tests")]

extern crate alloc;
extern crate core;

mod auth_scope;
mod common;
mod enforce_state;
mod hooks;
mod host_agent;
mod leases;
mod login_error_redirects;
mod notifications;
mod token_login;
mod websocket;

use core::time::Duration;
use std::{env, fs, path};

use futures_util::StreamExt as _;
use secrecy::SecretString;

use reqwest::{Client, StatusCode};

use common::{
    get_free_port, spawn_coordinator_with_config, spawn_host_agent_default, wait_for_agent_ready,
    wait_for_host_state, wait_for_listening,
};
use shuthost_coordinator::WsMessage;
use shuthost_coordinator::app::HostState;
use tokio::time;
use tokio_tungstenite::connect_async;

#[tokio::test]
async fn coordinator_config_loads() {
    let port = get_free_port();
    let _child = spawn_coordinator_with_config(
        port,
        &format!(
            r#"
        [server]
        port = {port}
        bind = "127.0.0.1"

        [hosts]

        [clients]
        "#
        ),
    );
    wait_for_listening(port, 2).await;
}

#[tokio::test]
async fn coordinator_and_agent_online_status() {
    let coord_port = get_free_port();
    let agent_port = get_free_port();
    let shared_secret = "testsecret";

    let _coordinator_child = spawn_coordinator_with_config(
        coord_port,
        &format!(
            r#"
        [server]
        port = {coord_port}
        bind = "127.0.0.1"

        [hosts.testhost]
        ip = "127.0.0.1"
        mac = "00:11:22:33:44:55"
        port = {agent_port}
        shared_secret = "{shared_secret}"

        [clients]
    "#
        ),
    );
    wait_for_listening(coord_port, 5).await;

    let _agent = spawn_host_agent_default(shared_secret, agent_port);

    // Wait for agent to be ready
    wait_for_agent_ready(agent_port, &SecretString::from(shared_secret), 5).await;

    assert!(
        wait_for_host_state(coord_port, "testhost", HostState::Online, 10).await,
        "Host should be online"
    );
}

#[tokio::test]
async fn lease_persistence_across_restarts() {
    let coord_port = get_free_port();
    let db_path = env::temp_dir().join(format!("shuthost_test_{coord_port}.db"));
    let agent_id = "testhost";
    let agent_port = get_free_port();
    let agent_secret = "testsecret";

    // Ensure clean start (including any SQLite WAL sidecars from a previous run)
    remove_db_files(&db_path);

    // NOTE: the DB is configured via the top-level `[db]` table. A `db_path`
    // key under `[server]` is silently ignored and leaves persistence disabled.
    let config = format!(
        r#"
        [server]
        port = {coord_port}
        bind = "127.0.0.1"

        [db]
        path = "{}"
        enable = true

        [hosts]
        [hosts."{agent_id}"]
        ip = "127.0.0.1"
        mac = "disableWOL"
        port = {agent_port}
        shared_secret = "{agent_secret}"

        [clients]
    "#,
        db_path.to_string_lossy()
    );

    // Start coordinator with database
    let coordinator_child = spawn_coordinator_with_config(coord_port, &config);
    wait_for_listening(coord_port, 5).await;

    let client = Client::new();

    // Take a lease via API
    let lease_url = format!("http://127.0.0.1:{coord_port}/api/lease/{agent_id}/take");
    let resp = client
        .post(&lease_url)
        .send()
        .await
        .expect("failed to take lease");
    assert!(resp.status().is_success());

    // Kill coordinator
    drop(coordinator_child);
    time::sleep(Duration::from_secs(1)).await;

    // Start coordinator again with same db
    let _coordinator_child2 = spawn_coordinator_with_config(coord_port, &config);
    wait_for_listening(coord_port, 5).await;

    // Verify the lease survived the restart by reading it back from the
    // WebSocket `Initial` payload (populated from the DB by `load_leases` at
    // startup). A release-API check alone would be vacuous: releasing a
    // non-existent lease also returns success.
    let ws_url = format!("ws://127.0.0.1:{coord_port}/ws");
    let (ws_stream, _) = connect_async(ws_url)
        .await
        .expect("failed to connect websocket");
    let (_write, mut read) = ws_stream.split();
    let initial_msg = read.next().await.unwrap().unwrap();
    let initial: WsMessage = serde_json::from_str(&initial_msg.to_string()).unwrap();
    let WsMessage::Initial(payload) = initial else {
        panic!("Expected Initial message after restart");
    };
    let lease_map = serde_json::to_value(&payload.lease_map).unwrap();
    let host_leases = &lease_map[agent_id];
    assert!(
        host_leases
            .as_array()
            .is_some_and(|leases| leases.iter().any(|l| l["type"] == "WebInterface")),
        "lease taken before restart should be reloaded from the DB after restart, \
         got lease_map: {lease_map}"
    );

    // Releasing the restored lease should still work.
    let release_url = format!("http://127.0.0.1:{coord_port}/api/lease/{agent_id}/release");
    let resp = client
        .post(&release_url)
        .send()
        .await
        .expect("failed to release lease");
    assert!(
        resp.status().is_success(),
        "Lease should be releasable after restart"
    );

    // Clean up
    remove_db_files(&db_path);
}

/// Removes a SQLite database file and its WAL sidecars (`-wal`, `-shm`) if present.
fn remove_db_files(db_path: &path::Path) {
    drop(fs::remove_file(db_path));
    drop(fs::remove_file(format!("{}-wal", db_path.display())));
    drop(fs::remove_file(format!("{}-shm", db_path.display())));
}

#[tokio::test]
async fn lease_non_existing_host_errors() {
    let port = get_free_port();
    let _child = spawn_coordinator_with_config(
        port,
        &format!(
            r#"
        [server]
        port = {port}
        bind = "127.0.0.1"

        [hosts]

        [clients]
        "#
        ),
    );
    wait_for_listening(port, 2).await;

    let client = Client::new();

    // Try to take lease for non-existing host
    let lease_url = format!("http://127.0.0.1:{port}/api/lease/nonexistinghost/take");
    let resp = client
        .post(&lease_url)
        .send()
        .await
        .expect("failed to send request");
    assert_eq!(
        resp.status(),
        StatusCode::NOT_FOUND,
        "Taking lease for non-existing host should return 404"
    );
}
