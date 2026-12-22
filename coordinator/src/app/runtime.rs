//! Background polling tasks for the coordinator.

use alloc::sync::Arc;
use core::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use std::collections::{HashMap, HashSet};

use futures::future;
use thiserror::Error as ThisError;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpStream, UdpSocket},
    sync::{
        RwLock,
        broadcast::{self, error::RecvError},
    },
    task::JoinSet,
    time::{Instant, MissedTickBehavior, interval, sleep, timeout_at},
};
use tracing::{debug, error, info, warn};
use web_push_native::jwt_simple::algorithms::ES256KeyPair;

use shuthost_common::{
    BroadcastMessage, HmacValidationResult, create_signed_message, parse_hmac_message,
    protocol::{InitSystem, OsType},
    validate_hmac_message,
};

use super::host_actor::HostStatus;
use super::state::{ConfigRx, ConfigTx, HostInstallInfo, HostState, OperationKind};
use crate::{
    app::{
        AppState, HostActorHandle, LeaseMap, LeaseRx, OperationFailureMap, WsTx,
        config_watcher::watch_config_file,
        db,
        host_actor::{FullHostEvent, HostEventType},
        host_control::spawn_handle_host_state,
        notifications::{EventKind, NotificationEvent},
        shared_watch_store::SharedWatchRx,
    },
    config::{Host, StructuredEventFilter, WebhookEventFilter},
    http::push,
    websocket::{DynamicConfig, FrontendHostConfig, WsMessage},
};

use crate::app::{host_control::HostWithName, notifications};

/// Receive one event from a broadcast channel, logging a warning on lag and breaking on close.
///
/// Takes a pre-resolved `Result<T, RecvError>` and evaluates to `T`. Must be used inside a `loop`.
macro_rules! next_broadcast_event {
    ($result:expr, $label:literal) => {
        match $result {
            Ok(e) => e,
            Err(RecvError::Lagged(n)) => {
                warn!(
                    concat!($label, ": missed {} events (broadcast channel lagged)"),
                    n
                );
                continue;
            }
            Err(RecvError::Closed) => break,
        }
    };
}

/// Poll a single host for its online status.
async fn poll_host_status(host: &HostWithName) -> (HostState, Option<HostInstallInfo>) {
    let addr = format!("{}:{}", host.host.ip, host.host.port);
    let deadline = Instant::now() + Duration::from_millis(900);

    let Ok(Ok(mut stream)) = timeout_at(deadline, TcpStream::connect(&addr)).await else {
        return (HostState::Offline, None);
    };

    let signed_message = create_signed_message("status", host.host.shared_secret.as_ref());
    if let Err(e) = stream.write_all(signed_message.as_bytes()).await {
        debug!("Failed to write to {}: {}", host.name, e);
        return (HostState::Offline, None);
    }

    let mut buf = vec![0u8; 256];
    let Ok(Ok(n)) = timeout_at(deadline, stream.read(&mut buf)).await else {
        return (HostState::Offline, None);
    };

    let resp = String::from_utf8_lossy(buf.get(..n).expect("n <= buf.len() by definition"));
    // Accept any non-error response as online
    if resp.contains("ERROR") {
        (HostState::Offline, None)
    } else {
        (HostState::Online, parse_install_info(&resp))
    }
}

fn parse_install_info(resp: &str) -> Option<HostInstallInfo> {
    const PREFIX: &str = "OK: status";
    let resp = resp.trim();
    let suffix = resp.strip_prefix(PREFIX)?.trim_start();
    let suffix = suffix.strip_prefix(';')?.trim();
    if suffix.is_empty() {
        return None;
    }
    let mut agent_version = None;
    let mut init_system = None;
    let mut os = None;
    let mut script_path = None;
    for section in suffix.split(';') {
        let section = section.trim();
        if let Some(v) = section.strip_prefix("agent_version=") {
            if !v.is_empty() {
                agent_version = Some(v.to_string());
            }
        } else if let Some(v) = section.strip_prefix("init_system=") {
            init_system = v.parse::<InitSystem>().ok();
        } else if let Some(v) = section.strip_prefix("os=") {
            os = v.parse::<OsType>().ok();
        } else if let Some(v) = section.strip_prefix("script_path=")
            && !v.is_empty()
        {
            script_path = Some(v.to_string());
        }
    }
    Some(HostInstallInfo {
        agent_version,
        init_system,
        os,
        script_path,
    })
}

async fn maybe_update_host_install_info(
    state: &AppState,
    hostname: &str,
    agent_version: String,
    init_system: InitSystem,
    os: OsType,
    script_path: Option<String>,
) {
    let new_info = HostInstallInfo {
        agent_version: Some(agent_version.clone()),
        init_system: Some(init_system),
        os: Some(os),
        script_path: script_path.clone(),
    };
    let mut info_map = state.host_install_info.write().await;
    let current = info_map.get(hostname);
    if current == Some(&new_info) {
        return;
    }

    info_map.insert(hostname.to_string(), new_info);
    drop(info_map);

    if let &Some(ref pool) = &state.db_pool {
        if let Err(e) = db::upsert_host_install_info(
            pool.clone(),
            hostname.to_string(),
            agent_version.clone(),
            init_system,
            os,
            script_path.clone(),
        )
        .await
        {
            error!(host = %hostname, "Failed to persist host install info: {e:#}");
        }

        if let Ok(mut host_stats) = db::get_all_host_stats(pool).await
            && let Some(mut stats) = host_stats.remove(hostname)
        {
            if state.host_actor.get_current_state(hostname) == HostState::Online {
                stats.is_online = true;
            }
            if let Err(_err) = state.ws_tx.send(WsMessage::HostStats {
                host: hostname.to_string(),
                stats,
            }) {
                debug!("No Websocket Subscribers for host stats");
            }
        }
    }
}

/// Poll a host until its state matches `desired_state` or timeout is reached. Updates global state.
///
/// # Errors
///
/// Returns an error if the polling times out or if there are issues with the host configuration.
#[derive(Debug, ThisError)]
pub(super) enum PollError {
    #[error("Timeout waiting for host '{host_name}' to become {desired_state:?}")]
    Timeout {
        host_name: String,
        desired_state: HostState,
    },
}

pub(super) async fn poll_until_host_state(
    host: &HostWithName,
    desired_state: HostState,
    deadline: Instant,
    poll_interval_ms: u64,
) -> Result<(), PollError> {
    let mut ticker = interval(Duration::from_millis(poll_interval_ms));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let (current_state, _) = poll_host_status(host).await;
        let tick_fut = ticker.tick();
        if current_state == desired_state {
            // State reached: the caller is responsible for informing the actor
            // (via transition_complete or apply_poll_results).
            return Ok(());
        }
        tick_fut.await; // wait for next tick before polling again
        if Instant::now() >= deadline {
            return Err(PollError::Timeout {
                host_name: host.name.clone(),
                desired_state,
            });
        }
    }
}

/// Start all background tasks for the HTTP server.
/// Returns a [`JoinSet`] that owns all spawned tasks; dropping it aborts them all.
pub(super) fn start_background_tasks(
    state: &AppState,
    config_tx: &ConfigTx,
    broadcast_socket: UdpSocket,
) -> JoinSet<()> {
    // TODO: move enforce_state handling into a dedicated task that watches host changes instead of inlining it into the polling task etc.
    let mut tasks = JoinSet::new();

    tasks.spawn(watch_config_file(
        state.config_path.clone(),
        config_tx.clone(),
    ));

    // Reconcile host state on lease changes (edge-triggered, per-host via actor event stream)
    tasks.spawn(reconcile_on_lease_change(state.clone()));

    tasks.spawn(listen_for_agent_startup(state.clone(), broadcast_socket));

    spawn_websocket_forwarders(
        &mut tasks,
        &state.ws_tx,
        state.operation_failures.subscribe(),
        state.config_rx.clone(),
        state.host_actor.clone(),
    );

    tasks.spawn(log_host_transitions(state.host_actor.subscribe_status()));

    tasks.spawn(persist_last_online(
        state.db_pool.clone(),
        state.host_actor.subscribe_status(),
    ));

    tasks.spawn(notify_for_online_durations(
        state.host_actor.subscribe_status(),
        state.online_since.clone(),
        state.db_pool.clone(),
        state.vapid_key.clone(),
        state.config_rx.clone(),
    ));

    // Forward lease changes into the HostActor event stream.
    tasks.spawn(forward_lease_events(
        state.leases.subscribe(),
        state.host_actor.clone(),
    ));

    // Consume the HostEvent stream to fire unscheduled push notifications.
    tasks.spawn(report_unscheduled_events(
        state.host_actor.subscribe_events(),
        state.leases.snapshot(),
        state.db_pool.clone(),
        state.vapid_key.clone(),
        state.config_rx.clone(),
    ));

    // Spawn this last since other tasks may depend on some changes triggered by this task, e.g. last-online.
    tasks.spawn(poll_host_statuses(state.clone()));

    tasks.spawn(super::update_check::check_for_updates_loop(state.clone()));

    tasks
}

fn spawn_websocket_forwarders(
    tasks: &mut JoinSet<()>,
    ws_tx: &WsTx,
    mut op_failure_rx: SharedWatchRx<OperationFailureMap>,
    config_rx: ConfigRx,
    host_actor: HostActorHandle,
) {
    // Forwards host state and lease changes to WebSocket clients via the actor event stream.
    // StateChanged → full HostStatus snapshot (with config-defined hosts filled in as Offline).
    // LeaseChanged  → per-host LeaseUpdate.
    let ws_tx_events = ws_tx.clone();
    let config_rx_for_status = config_rx.clone();
    tasks.spawn(async move {
        let mut events_rx = host_actor.subscribe_events();
        loop {
            let event = next_broadcast_event!(events_rx.recv().await, "ws_forwarder");
            let msg = match event.event {
                HostEventType::StateChanged { .. } => {
                    let mut status_map = host_actor.borrow().as_ref().clone();
                    let config = config_rx_for_status.borrow();
                    for host in config.hosts.keys() {
                        status_map.entry(host.clone()).or_insert(HostState::Offline);
                    }
                    WsMessage::HostStatus(status_map)
                }
                HostEventType::LeaseChanged { leases, .. } => WsMessage::LeaseUpdate {
                    host: event.host,
                    leases,
                },
            };
            if ws_tx_events.send(msg).is_err() {
                debug!("No Websocket Subscribers");
            }
        }
    });

    // Forwards operation failure state changes to websocket client loops
    let ws_tx_failure = ws_tx.clone();
    tasks.spawn(async move {
        while op_failure_rx.changed().await.is_ok() {
            let msg = WsMessage::OperationFailed(op_failure_rx.borrow().as_ref().clone());
            if ws_tx_failure.send(msg).is_err() {
                debug!("No Websocket Subscribers");
            }
        }
    });

    let mut config_rx = config_rx;
    let ws_tx_config = ws_tx.clone();
    tasks.spawn(async move {
        while config_rx.changed().await.is_ok() {
            let config = config_rx.borrow();
            let dynamic_host_config = DynamicConfig {
                hosts: config.hosts.keys().cloned().collect::<Vec<_>>(),
                clients: config.clients.keys().cloned().collect::<Vec<_>>(),
                host_config_map: config
                    .hosts
                    .iter()
                    .map(|(name, host)| (name.clone(), FrontendHostConfig::from(host)))
                    .collect(),
            };
            let msg = WsMessage::ConfigChanged(dynamic_host_config);
            if ws_tx_config.send(msg).is_err() {
                debug!("No Websocket Subscribers");
            }
        }
    });
}

async fn persist_last_online(
    db_pool: Option<db::DbPool>,
    mut hoststatus_rx: SharedWatchRx<HostStatus>,
) {
    if let Some(pool) = db_pool {
        let mut prev = hoststatus_rx.borrow().clone();
        while hoststatus_rx.changed().await.is_ok() {
            let current = hoststatus_rx.borrow().clone();
            for (host, h_state) in current.iter() {
                if prev.get(host) != Some(h_state) && *h_state == HostState::Online {
                    let pool = pool.clone();
                    let host = host.clone();
                    tokio::spawn(async move {
                        if let Err(e) = db::upsert_host_last_online(pool, host.clone()).await {
                            error!(host = %host, "Failed to upsert host last_online: {e:#}");
                        }
                    });
                }
            }
            prev = current;
        }
    }
}

async fn log_host_transitions(mut hoststatus_rx: SharedWatchRx<HostStatus>) {
    let mut prev = hoststatus_rx.borrow().clone();
    while hoststatus_rx.changed().await.is_ok() {
        let current = hoststatus_rx.borrow().clone();
        for (host, h_state) in current.iter() {
            if prev.get(host) != Some(h_state) {
                info!(host = %host, state = ?h_state, "Host status changed");
            }
        }
        prev = current;
    }
}

async fn notify_for_online_durations(
    mut hoststatus_rx: SharedWatchRx<HostStatus>,
    online_since: Arc<RwLock<HashMap<String, Instant>>>,
    db_pool: Option<db::DbPool>,
    vapid_key: Option<Arc<ES256KeyPair>>,
    config_rx: ConfigRx,
) {
    let mut prev = hoststatus_rx.borrow().clone();
    while hoststatus_rx.changed().await.is_ok() {
        let current = hoststatus_rx.borrow().clone();
        for (host, h_state) in current.iter() {
            if prev.get(host) == Some(h_state) {
                continue;
            }
            match *h_state {
                HostState::Online => {
                    let now = Instant::now();
                    online_since.write().await.insert(host.clone(), now);

                    if let (Some(pool), Some(vapid_key)) = (db_pool.clone(), vapid_key.clone()) {
                        let host_clone = host.clone();
                        let online_since_clone = online_since.clone();
                        let vapid_key_clone = vapid_key.clone();
                        let pool_clone = pool.clone();
                        tokio::spawn(async move {
                            spawn_push_online_for_timers(
                                &host_clone,
                                now,
                                &online_since_clone,
                                &pool_clone,
                                &vapid_key_clone,
                            )
                            .await;
                        });
                    }
                    spawn_webhook_online_for_timers(host, now, &online_since, &config_rx);
                }
                HostState::Offline => {
                    online_since.write().await.remove(host);
                }
                HostState::Waking | HostState::ShuttingDown => {}
            }
        }
        prev = current;
    }
}

/// Determine whether the given host configuration and observed runtime state
/// warrant spawning a control task to enforce the desired state.
///
/// * `host_cfg` - the configuration for the host, which contains the
///   `enforce_state` flag.
/// * `lease_set` - the set of active lease holders for the host; non-empty means
///   the host should be running.
/// * `current_state` - the most recently observed state of the host.
/// * `stable_for` - how long the last state transition has been stable.
///
/// Returns `true` if an action should be spawned. Note that callers are
/// responsible for applying the stabilization threshold and actually spawning a
/// task.
fn should_enforce_action(
    host_cfg: &Host,
    lease_set: &super::host_control::LeaseSources,
    current_state: HostState,
    stable_for: Duration,
    threshold: Duration,
) -> bool {
    if !host_cfg.enforce_state {
        return false;
    }

    // Don't trigger while a control task is already in-flight.
    if current_state.is_transitioning() {
        return false;
    }

    let desired_running = !lease_set.is_empty();
    let is_running = current_state == HostState::Online;
    let needs_action = (desired_running && !is_running) || (!desired_running && is_running);

    needs_action && stable_for >= threshold
}

/// Background task: periodically polls each host for status by attempting a TCP connection and HMAC ping.
/// For hosts with `enforce_state = true`, also re-triggers control if the actual state diverges from
/// the lease-implied desired state (after a stabilization delay).
///
/// The logic determining whether an enforcement action should be triggered is
/// factored into `should_enforce_action` which makes it easy to unit test.
async fn poll_host_statuses(state: AppState) {
    let poll_interval = Duration::from_secs(state.runtime.status_poll_interval_secs);
    let enforce_threshold = Duration::from_secs(state.runtime.enforce_stabilization_threshold_secs);
    let mut ticker = interval(poll_interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // Tracks when each host's state last changed (to enforce stability when updates come in from multiple sources).
    let mut state_timestamps: HashMap<String, Instant> = HashMap::new();

    loop {
        let poll_start = Instant::now();
        let config = state.config_rx.borrow().clone();
        // Snapshot the current status before polling so we can detect changes.
        let pre_poll_status = state.host_actor.snapshot();

        // Read IP/port overrides once per poll cycle into an owned map so the
        // read-guard is dropped before the async join_all below.
        let ip_overrides: HashMap<String, (String, u16)> = {
            let overrides = state.host_overrides.read().await;
            overrides
                .iter()
                .map(|(k, v)| (k.clone(), (v.ip.clone(), v.port)))
                .collect()
        };

        let futures = config.hosts.iter().map(|(name, host)| {
            let name = name.clone();
            let mut host_clone = host.clone();
            let (ip, port) = ip_overrides.get(name.as_str()).map_or_else(
                || (host_clone.ip.clone(), host_clone.port),
                |&(ref ip, port)| (ip.clone(), port),
            );
            host_clone.ip = ip;
            host_clone.port = port;
            let host_with_name = HostWithName {
                name: name.clone(),
                host: host_clone,
            };
            async move {
                let polled = poll_host_status(&host_with_name).await;
                debug!(
                    "Polled {} at {}:{} - state: {:?}",
                    host_with_name.name, host_with_name.host.ip, host_with_name.host.port, polled.0
                );
                (name, polled)
            }
        });

        let results = future::join_all(futures).await;

        // Update install info from poll results.
        for &(ref host_name, (_, ref install_info)) in &results {
            if let Some(info) = install_info.clone()
                && let (Some(version), Some(init_system), Some(os)) =
                    (info.agent_version, info.init_system, info.os)
            {
                maybe_update_host_install_info(
                    &state,
                    host_name,
                    version,
                    init_system,
                    os,
                    info.script_path,
                )
                .await;
            }
        }

        // Apply polled states to the actor, which will skip any host with an active control task.
        // The oneshot reply carries the post-apply snapshot, so the change comparison below
        // is guaranteed to observe the updates from this poll cycle rather than potentially
        // stale watch state.
        let poll_iter = results
            .iter()
            .map(|&(ref name, (ref polled_state, _))| (name.clone(), *polled_state));
        let post_poll_status = state.host_actor.apply_poll_results(poll_iter).await;

        // TODO: move this elsewhere, into a consumer of the host status stream.
        // Record timestamps for state-changed hosts (for enforce stabilization timer).
        // We compare the post-poll snapshot with the pre-poll snapshot.
        for (host, new_state) in post_poll_status.iter() {
            if pre_poll_status.get(host) != Some(new_state) {
                state_timestamps.insert(host.clone(), poll_start);
            }
        }

        // Enforce state for hosts that opt in, after a stabilization delay.
        let leases_snapshot = state.leases.snapshot();
        for (host_name, host_cfg) in &config.hosts {
            let lease_set = leases_snapshot.get(host_name).cloned().unwrap_or_default();
            let current_state = state.host_actor.get_current_state(host_name);

            let stable_for = state_timestamps
                .get(host_name)
                .map_or(enforce_threshold, Instant::elapsed);

            if should_enforce_action(
                host_cfg,
                &lease_set,
                current_state,
                stable_for,
                enforce_threshold,
            ) {
                spawn_handle_host_state(host_name, &state);
            }
        }

        ticker.tick().await;
    }
}

/// Reads the current webhook config for `hostname` and spawns a deferred timer task
/// for each `OnlineFor` filter that matches. Each task sleeps until the configured
/// duration elapses, re-reads the live webhook config (to respect hot-reloads), then
/// verifies the host is still in the same online session before firing.
fn spawn_webhook_online_for_timers(
    host: &str,
    session_start: Instant,
    online_since: &Arc<RwLock<HashMap<String, Instant>>>,
    config_rx: &ConfigRx,
) {
    let durations: HashSet<u64> = config_rx
        .borrow()
        .notifications
        .webhooks
        .iter()
        .flat_map(|webhook| {
            webhook.events.iter().flatten().filter_map(|f| match f {
                &WebhookEventFilter::Structured(StructuredEventFilter::OnlineFor {
                    duration_secs,
                    ref hosts,
                }) if hosts.is_none()
                    || hosts
                        .as_ref()
                        .is_some_and(|hs| hs.iter().any(|h| h == host)) =>
                {
                    Some(duration_secs)
                }
                _ => None,
            })
        })
        .collect();

    for duration_secs in durations {
        let host_name = host.to_string();
        let online_since = online_since.clone();
        let config_rx = config_rx.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(duration_secs)).await;
            // Only fire if the host is still in the same online session.
            if online_since.read().await.get(&host_name) != Some(&session_start) {
                return;
            }
            let webhooks = config_rx.borrow().notifications.webhooks.clone();
            notifications::dispatch(
                notifications::NotificationEvent {
                    host: host_name,
                    kind: notifications::EventKind::OnlineFor {
                        online_for_secs: duration_secs,
                    },
                },
                &webhooks,
                None,
                None,
            )
            .await;
        });
    }
}

/// Fetches PWA push subscriptions for `hostname` from the database and spawns a
/// deferred timer task for each one. Each task sleeps for the subscribed duration,
/// then checks that the host is still in the same online session (via `online_since`)
/// before sending the push notification.
async fn spawn_push_online_for_timers(
    hostname: &str,
    session_start: Instant,
    online_since: &Arc<RwLock<HashMap<String, Instant>>>,
    pool: &db::DbPool,
    vapid_key: &Arc<ES256KeyPair>,
) {
    match db::get_subscriptions_for_host_online_for(pool, hostname).await {
        Ok(subs) if !subs.is_empty() => {
            for (sub, duration_secs) in subs {
                let duration = Duration::from_secs(u64::try_from(duration_secs).unwrap_or(0));
                let hostname = hostname.to_string();
                let online_since = online_since.clone();
                let vapid_key = vapid_key.clone();
                let pool = pool.clone();
                tokio::spawn(async move {
                    sleep(duration).await;
                    // Only fire if the host is still in the same online session.
                    if online_since.read().await.get(&hostname) != Some(&session_start) {
                        return;
                    }
                    let payload = push::NotificationPayload::with_data(
                        format!("{hostname} has been online for {duration_secs} seconds"),
                        push::HostSpecificNotificationData { hostname },
                    )
                    .into_json();
                    push::send_push_notifications(&vapid_key, &pool, &[sub], &payload).await;
                });
            }
        }
        Ok(_) => {}
        Err(e) => {
            error!(host = %hostname, "Failed to fetch online-for push subscriptions: {e:#}");
        }
    }
}

/// Background task: consumes the [`FullHostEvent`] stream and fires push notifications
/// for unscheduled host state transitions.
///
/// An event is "unscheduled" when:
/// - `coordinator_initiated` is `false` (change not driven by a coordinator control task), AND
/// - `Offline → Online` with no active leases (host booted without coordinator involvement), OR
/// - `Online → Offline` while leases are held (host went offline unexpectedly).
///
/// `current_leases` is kept up-to-date by consuming [`HostEventType::LeaseChanged`] events from
/// the **same** broadcast channel as [`HostEventType::StateChanged`]. Because both event kinds
/// are ordered within a single channel, a `StateChanged` can never be observed before a
/// `LeaseChanged` that happened earlier in the actor — eliminating the `tokio::select!` ordering
/// race of the previous implementation. No direct lease-store subscription is needed.
async fn report_unscheduled_events(
    mut events_rx: broadcast::Receiver<FullHostEvent>,
    initial_leases: Arc<LeaseMap>,
    db_pool: Option<db::DbPool>,
    vapid_key: Option<Arc<ES256KeyPair>>,
    config_rx: ConfigRx,
) {
    let mut current_leases = initial_leases;
    loop {
        let event = next_broadcast_event!(events_rx.recv().await, "report_unscheduled_events");

        // Keep current_leases up-to-date from lease events in the same stream.
        if let &HostEventType::LeaseChanged { ref all_leases, .. } = &event.event {
            current_leases = Arc::clone(all_leases);
            continue;
        }

        let Some(to) = unscheduled_transition_to(&event, &current_leases) else {
            continue;
        };

        use HostState as HS;
        let notification_event = match to {
            HS::Online => NotificationEvent {
                host: event.host.clone(),
                kind: EventKind::Unscheduled {
                    kind: OperationKind::Startup,
                },
            },
            HS::Offline => NotificationEvent {
                host: event.host.clone(),
                kind: EventKind::Unscheduled {
                    kind: OperationKind::Shutdown,
                },
            },
            HS::Waking | HS::ShuttingDown => continue,
        };

        let webhooks = config_rx.borrow().notifications.webhooks.clone();
        let pool_clone = db_pool.clone();
        let vapid_clone = vapid_key.clone();
        tokio::spawn(async move {
            notifications::dispatch(
                notification_event,
                &webhooks,
                pool_clone.as_ref(),
                vapid_clone.as_ref(),
            )
            .await;
        });
    }
}

/// Background task: watches the lease store and forwards per-host lease changes
/// into the [`HostActorHandle`] event stream so all consumers can use a single stream.
async fn forward_lease_events(mut leases_rx: LeaseRx, host_actor: HostActorHandle) {
    let mut prev_leases: Arc<LeaseMap> = leases_rx.borrow_and_update().clone();
    while leases_rx.changed().await.is_ok() {
        let new_leases: Arc<LeaseMap> = leases_rx.borrow_and_update().clone();
        // Notify the actor for each host whose lease set changed.
        let all_hosts: HashSet<&str> = prev_leases
            .keys()
            .chain(new_leases.keys())
            .map(String::as_str)
            .collect();
        for host in all_hosts {
            if prev_leases.get(host) != new_leases.get(host) {
                let leases = new_leases.get(host).cloned().unwrap_or_default();
                host_actor
                    .notify_lease_changed(host.to_string(), leases, Arc::clone(&new_leases))
                    .await;
            }
        }
        prev_leases = new_leases;
    }
}

/// Background task: reconcile host control on every per-host lease change.
///
/// Consumes [`HostEventType::LeaseChanged`] events from the actor's broadcast stream
/// (populated by [`forward_lease_events`]). Each event carries the new lease set for
/// exactly the host that changed, so no full-map diff or `prev_desired` tracking is needed.
///
/// On broadcast lag the missed events are simply skipped; any divergence for hosts with
/// `enforce_state = true` will be caught by the periodic poller.
async fn reconcile_on_lease_change(state: AppState) {
    let mut events_rx = state.host_actor.subscribe_events();
    loop {
        let event = next_broadcast_event!(events_rx.recv().await, "reconcile_on_lease_change");

        let HostEventType::LeaseChanged { leases, .. } = event.event else {
            continue;
        };
        let host_name = &event.host;
        let desired_running = !leases.is_empty();

        let current_state = state.host_actor.get_current_state(host_name);

        // Skip hosts already in a transition — the in-flight task re-checks on completion.
        if current_state.is_transitioning() {
            continue;
        }

        if desired_running != (current_state == HostState::Online) {
            spawn_handle_host_state(host_name, &state);
        }
    }
}

/// Background task: listens on the pre-bound UDP socket for agent startup announcements.
/// When a valid signed broadcast is received, the host is immediately marked Online and any
/// IP/port differences are persisted as overrides.
///
/// The socket is bound once at startup. `broadcast_port` changes in the config file are never
/// propagated at runtime (the config watcher only applies `[hosts]` and `[clients]` changes),
/// so no port-change handling is needed here.
async fn listen_for_agent_startup(state: AppState, socket: UdpSocket) {
    let bound_port = socket.local_addr().map_or(0, |a| a.port());
    let mut buf = vec![0u8; 4096];
    loop {
        match socket.recv_from(&mut buf).await {
            Ok((n, peer_addr)) => {
                let data = buf
                    .get(..n)
                    .expect("n should be <= buf.size by definition")
                    .to_vec();
                handle_startup_packet(&data, peer_addr, &state).await;
            }
            Err(e) => {
                error!("UDP receive error on port {bound_port}: {e}");
            }
        }
    }
}

/// Process a single UDP packet received on the broadcast port.
async fn handle_startup_packet(data: &[u8], peer_addr: SocketAddr, state: &AppState) {
    let Ok(raw) = str::from_utf8(data) else {
        debug!("Received non-UTF-8 startup packet from {peer_addr}, ignoring");
        return;
    };

    let Some(startup) = parse_startup_broadcast(raw, peer_addr) else {
        return;
    };

    let hostname = &startup.hostname;
    let Some(host_cfg) = lookup_host_config(state, hostname, peer_addr) else {
        return;
    };

    if !validate_startup_hmac(raw, &host_cfg, peer_addr, hostname) {
        return;
    }

    info!("Received valid startup broadcast from host '{hostname}' at {peer_addr}");

    state.host_actor.startup_broadcast(hostname).await;

    maybe_update_host_install_info(
        state,
        hostname,
        startup.agent_version.clone(),
        startup.init_system,
        startup.os,
        None,
    )
    .await;
    persist_host_override_if_needed(state, hostname, &host_cfg, &startup).await;
}

fn parse_startup_broadcast(
    raw: &str,
    peer_addr: SocketAddr,
) -> Option<shuthost_common::StartupBroadcast> {
    // The signed message format is "timestamp|{json}|signature".
    // We extract the JSON so we can look up the host's secret before doing full HMAC validation.
    let Some((_, json_payload, _)) = parse_hmac_message(raw) else {
        debug!("Malformed startup packet from {peer_addr}");
        return None;
    };

    match serde_json::from_str::<BroadcastMessage>(&json_payload) {
        Ok(BroadcastMessage::AgentStartup(startup)) => Some(startup),
        Err(e) => {
            debug!("Failed to parse startup broadcast JSON from {peer_addr}: {e}");
            None
        }
    }
}

fn lookup_host_config(state: &AppState, hostname: &str, peer_addr: SocketAddr) -> Option<Host> {
    let config = state.config_rx.borrow().clone();
    match config.hosts.get(hostname).cloned() {
        Some(cfg) => Some(cfg),
        None => {
            debug!("Startup broadcast for unknown host '{hostname}' from {peer_addr}, ignoring");
            None
        }
    }
}

fn validate_startup_hmac(
    raw: &str,
    host_cfg: &Host,
    peer_addr: SocketAddr,
    hostname: &str,
) -> bool {
    let mac_is_valid = matches!(
        validate_hmac_message(raw, &host_cfg.shared_secret),
        HmacValidationResult::Valid(_)
    );
    if !mac_is_valid {
        debug!("Invalid HMAC on startup broadcast from {peer_addr} claiming to be '{hostname}'");
    }
    mac_is_valid
}

async fn persist_host_override_if_needed(
    state: &AppState,
    hostname: &str,
    host_cfg: &Host,
    startup: &shuthost_common::StartupBroadcast,
) {
    let agent_ip = &startup.ip_address;
    let agent_port = startup.port;

    // Validate the agent-reported IP address before trusting/persisting it.
    let agent_ip_trimmed = agent_ip.trim();
    let parsed_ip = agent_ip_trimmed.parse::<IpAddr>();
    if let Err(e) = parsed_ip {
        warn!(
            "Ignoring invalid agent IP address '{}' for host '{}': {e}",
            agent_ip, hostname
        );
        return;
    }

    if agent_ip != &host_cfg.ip || agent_port != host_cfg.port {
        warn!(
            "Host '{hostname}' address differs from config: config={}:{}, agent={}:{}; storing override",
            host_cfg.ip, host_cfg.port, agent_ip, agent_port
        );

        {
            let mut overrides = state.host_overrides.write().await;
            overrides.insert(
                hostname.to_string(),
                db::HostOverride {
                    ip: agent_ip.clone(),
                    port: agent_port,
                },
            );
        }

        if let Some(ref pool) = state.db_pool
            && let Err(e) = db::upsert_host_ip_override(pool, hostname, agent_ip, agent_port).await
        {
            error!("Failed to persist IP override for '{hostname}': {e}");
        }
    } else {
        // The agent-reported address matches the static config again.
        // Clear any existing override from memory and the database.
        let mut removed_override = false;
        {
            let mut overrides = state.host_overrides.write().await;
            if overrides.remove(hostname).is_some() {
                removed_override = true;
            }
        }

        if removed_override
            && let Some(ref pool) = state.db_pool
            && let Err(e) = db::delete_host_ip_override(pool, hostname).await
        {
            error!("Failed to clear IP override for '{hostname}': {e}");
        }
    }
}

/// If `event` represents an unscheduled host state transition, returns the target
/// [`HostState`]; otherwise returns `None`.
///
/// A transition is "unscheduled" when it was not driven by the coordinator and
/// represents a surprising change:
/// - `Offline → Online` with no active leases (host booted on its own), or
/// - `Online → Offline` while leases are held (host went offline unexpectedly).
///
/// Non-`StateChanged` events, coordinator-initiated transitions, and transitions
/// involving intermediate states (`Waking`, `ShuttingDown`) all return `None`.
fn unscheduled_transition_to(event: &FullHostEvent, leases: &LeaseMap) -> Option<HostState> {
    let HostEventType::StateChanged {
        from,
        to,
        coordinator_initiated,
    } = event.event
    else {
        return None;
    };
    if coordinator_initiated {
        return None;
    }
    let has_leases = leases.get(&event.host).is_some_and(|s| !s.is_empty());
    match (from, to) {
        // Host came online without the coordinator waking it.
        (HostState::Offline, HostState::Online) if !has_leases => Some(to),
        // Host went offline while the coordinator expected it to stay up.
        (HostState::Online, HostState::Offline) if has_leases => Some(to),
        _ => None,
    }
}

// -------------------------------------------------------------
// Unit tests for enforcement-related code
// -------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::host_control::{LeaseSource, LeaseSources};
    use alloc::sync::Arc;
    use core::time::Duration;
    use std::collections::HashSet;

    const ENFORCE_STABILIZATION_THRESHOLD: Duration = Duration::from_secs(5);

    fn make_host(enforce: bool) -> Host {
        Host {
            ip: String::new(),
            mac: String::new(),
            port: 0,
            shared_secret: Arc::new(secrecy::SecretString::new(String::new().into())),
            enforce_state: enforce,
            wake_timeout_secs: None,
            shutdown_timeout_secs: None,
            pre_startup: None,
            post_shutdown: None,
        }
    }

    #[test]
    fn should_enforce_respects_flag_and_state() {
        let cfg = make_host(false);
        let lease_set: LeaseSources = HashSet::new();

        // enforce_state disabled -> never trigger
        assert!(!should_enforce_action(
            &cfg,
            &lease_set,
            HostState::Offline,
            Duration::ZERO,
            ENFORCE_STABILIZATION_THRESHOLD,
        ));

        let cfg = make_host(true);
        // no mismatch: both offline
        assert!(!should_enforce_action(
            &cfg,
            &lease_set,
            HostState::Offline,
            Duration::from_secs(100),
            ENFORCE_STABILIZATION_THRESHOLD,
        ));
        // mismatch but short stable time
        let lease_set: LeaseSources = vec![LeaseSource::WebInterface].into_iter().collect();
        assert!(!should_enforce_action(
            &cfg,
            &lease_set,
            HostState::Offline,
            Duration::from_secs(1),
            ENFORCE_STABILIZATION_THRESHOLD,
        ));
    }

    #[test]
    fn should_enforce_checks_threshold() {
        let cfg = make_host(true);
        let lease_set: LeaseSources = vec![LeaseSource::WebInterface].into_iter().collect();
        let current = HostState::Offline;
        assert!(!should_enforce_action(
            &cfg,
            &lease_set,
            current,
            ENFORCE_STABILIZATION_THRESHOLD
                .checked_sub(Duration::from_secs(1))
                .unwrap(),
            ENFORCE_STABILIZATION_THRESHOLD,
        ));
        assert!(should_enforce_action(
            &cfg,
            &lease_set,
            current,
            ENFORCE_STABILIZATION_THRESHOLD,
            ENFORCE_STABILIZATION_THRESHOLD,
        ));
    }

    use crate::app::{
        LeaseMap,
        host_actor::{FullHostEvent, HostEventType},
    };

    fn make_state_event(
        host: &str,
        from: HostState,
        to: HostState,
        coordinator_initiated: bool,
    ) -> FullHostEvent {
        FullHostEvent {
            host: host.to_string(),
            event: HostEventType::StateChanged {
                from,
                to,
                coordinator_initiated,
            },
        }
    }

    fn leases_for(host: &str, sources: LeaseSources) -> Arc<LeaseMap> {
        let mut m = LeaseMap::new();
        m.insert(host.to_string(), sources);
        Arc::new(m)
    }

    #[test]
    fn unscheduled_transition_to_coordinator_initiated_returns_none() {
        let empty = Arc::new(LeaseMap::new());
        let e = make_state_event("h", HostState::Offline, HostState::Online, true);
        assert!(unscheduled_transition_to(&e, &empty).is_none());
        let e = make_state_event("h", HostState::Online, HostState::Offline, true);
        let held = leases_for("h", vec![LeaseSource::WebInterface].into_iter().collect());
        assert!(unscheduled_transition_to(&e, &held).is_none());
    }

    #[test]
    fn unscheduled_transition_to_non_state_changed_returns_none() {
        let empty = Arc::new(LeaseMap::new());
        let e = FullHostEvent {
            host: "h".to_string(),
            event: HostEventType::LeaseChanged {
                leases: HashSet::new(),
                all_leases: empty.clone(),
            },
        };
        assert!(unscheduled_transition_to(&e, &empty).is_none());
    }

    #[test]
    fn unscheduled_transition_to_offline_to_online() {
        // Unscheduled only when no leases are held
        let empty = Arc::new(LeaseMap::new());
        let e = make_state_event("h", HostState::Offline, HostState::Online, false);
        assert_eq!(
            unscheduled_transition_to(&e, &empty),
            Some(HostState::Online)
        );
        let held = leases_for("h", vec![LeaseSource::WebInterface].into_iter().collect());
        assert!(unscheduled_transition_to(&e, &held).is_none());
    }

    #[test]
    fn unscheduled_transition_to_online_to_offline() {
        // Unscheduled only when leases are still held
        let e = make_state_event("h", HostState::Online, HostState::Offline, false);
        let held = leases_for("h", vec![LeaseSource::WebInterface].into_iter().collect());
        assert_eq!(
            unscheduled_transition_to(&e, &held),
            Some(HostState::Offline)
        );
        let empty = Arc::new(LeaseMap::new());
        assert!(unscheduled_transition_to(&e, &empty).is_none());
    }

    #[test]
    fn parse_install_info_accepts_extended_status() {
        assert!(parse_install_info("OK: status").is_none());
        assert_eq!(
            parse_install_info("OK: status;agent_version=v1.2.3").map(|i| i.agent_version),
            Some(Some("v1.2.3".to_string()))
        );
        assert_eq!(
            parse_install_info("OK: status;agent_version=v1.2.3; init_system=systemd; os=linux")
                .map(|i| (i.agent_version, i.init_system, i.os, i.script_path)),
            Some((
                Some("v1.2.3".to_string()),
                Some(InitSystem::Systemd),
                Some(OsType::Linux),
                None,
            ))
        );
        assert_eq!(
            parse_install_info("OK: status;agent_version=v1.2.3; script_path=/tmp/foo.sh")
                .map(|i| (i.agent_version, i.script_path)),
            Some((Some("v1.2.3".to_string()), Some("/tmp/foo.sh".to_string())))
        );
        assert_eq!(
            parse_install_info("OK: status;agent_version=").map(|i| i.agent_version),
            Some(None)
        );
        assert_eq!(
            parse_install_info("OK: status;other=1").map(|i| i.agent_version),
            Some(None)
        );
    }

    // -----------------------------------------------------------------
    // UDP startup-broadcast handling: packet parsing, status marking,
    // and IP/port override update & clear behavior.
    //
    // The HMAC/framing primitives themselves (`validate_hmac_message`,
    // `parse_hmac_message`) are covered in `common/src/validation.rs`;
    // the tests here exercise the coordinator wiring around them.
    // -----------------------------------------------------------------

    use crate::app::{LeaseStore, OperationFailureStore, RwMap};
    use crate::config::{AuthConfig, ControllerConfig, RuntimeConfig};
    use crate::http::auth;
    use secrecy::SecretString;
    use shuthost_common::{StartupBroadcast, sign_hmac, unix_time_seconds};
    use std::path::{Path, PathBuf};
    use tokio::sync::watch;
    use tokio::task::yield_now;

    const TEST_SECRET: &str = "coordinator-test-secret";
    const OTHER_SECRET: &str = "some-other-secret";

    fn secret(value: &str) -> SecretString {
        SecretString::from(value.to_string())
    }

    fn make_host_addr(ip: &str, port: u16, secret_value: &str) -> Host {
        Host {
            ip: ip.to_string(),
            mac: "aa:bb:cc:dd:ee:ff".to_string(),
            port,
            shared_secret: Arc::new(secret(secret_value)),
            enforce_state: false,
            wake_timeout_secs: None,
            shutdown_timeout_secs: None,
            pre_startup: None,
            post_shutdown: None,
        }
    }

    fn startup_broadcast(hostname: &str, ip: &str, port: u16) -> StartupBroadcast {
        StartupBroadcast {
            hostname: hostname.to_string(),
            agent_version: "agent-1.2.3".to_string(),
            port,
            mac_address: "aa:bb:cc:dd:ee:ff".to_string(),
            ip_address: ip.to_string(),
            timestamp: unix_time_seconds(),
            init_system: InitSystem::Systemd,
            os: OsType::Linux,
        }
    }

    fn startup_json(startup: &StartupBroadcast) -> String {
        serde_json::to_string(&BroadcastMessage::AgentStartup(startup.clone())).unwrap()
    }

    /// A packet signed with the current timestamp ("ts|json|sig").
    fn signed_packet(startup: &StartupBroadcast, key: &SecretString) -> String {
        create_signed_message(&startup_json(startup), key)
    }

    /// A packet signed with an explicit (possibly stale) timestamp.
    fn signed_packet_at(startup: &StartupBroadcast, key: &SecretString, ts: u64) -> String {
        let inner = format!("{ts}|{}", startup_json(startup));
        format!("{inner}|{}", sign_hmac(&inner, key))
    }

    fn peer_addr() -> SocketAddr {
        SocketAddr::from(([192, 168, 1, 50], 5757))
    }

    /// Minimal [`AppState`] for startup-broadcast tests.
    ///
    /// `hosts` entries are `(name, ip, port)`; every host uses `TEST_SECRET`
    /// as its shared secret. When `with_db` is set, an in-memory SQLite pool
    /// is attached so override persistence can be verified.
    async fn make_startup_state(hosts: &[(&str, &str, u16)], with_db: bool) -> AppState {
        let db_pool = if with_db {
            Some(db::init(Path::new(":memory:")).await.unwrap())
        } else {
            None
        };
        let mut config = ControllerConfig::default();
        for &(name, ip, port) in hosts {
            config
                .hosts
                .insert(name.to_string(), make_host_addr(ip, port, TEST_SECRET));
        }
        AppState {
            config_path: PathBuf::from("startup-test"),
            config_rx: watch::channel(Arc::new(config)).1,
            host_actor: HostActorHandle::spawn(HashMap::new()),
            ws_tx: broadcast::channel(16).0,
            leases: LeaseStore::new(LeaseMap::default()).0,
            host_overrides: RwMap::default(),
            host_install_info: RwMap::default(),
            auth: Arc::new(
                auth::Runtime::from_config(&AuthConfig::default(), None)
                    .await
                    .expect("failed to initialize auth runtime"),
            ),
            tls_enabled: false,
            runtime: RuntimeConfig::default(),
            db_pool,
            vapid_key: None,
            operation_failures: OperationFailureStore::new(HashMap::new()).0,
            online_since: RwMap::default(),
            latest_release: Arc::default(),
        }
    }

    // ---------------------------------------------------------------
    // Parsing
    // ---------------------------------------------------------------

    #[test]
    fn parse_startup_broadcast_accepts_valid_packet() {
        let startup = startup_broadcast("srv", "10.0.0.5", 9001);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        let parsed = parse_startup_broadcast(&raw, peer_addr()).unwrap();
        assert_eq!(parsed.hostname, "srv");
        assert_eq!(parsed.ip_address, "10.0.0.5");
        assert_eq!(parsed.port, 9001);
        assert_eq!(parsed.agent_version, "agent-1.2.3");
        assert_eq!(parsed.mac_address, "aa:bb:cc:dd:ee:ff");
        assert_eq!(parsed.init_system, InitSystem::Systemd);
        assert_eq!(parsed.os, OsType::Linux);
    }

    #[test]
    fn parse_startup_broadcast_rejects_invalid_json() {
        let raw = create_signed_message("this is not json", &secret(TEST_SECRET));
        assert!(parse_startup_broadcast(&raw, peer_addr()).is_none());
    }

    #[test]
    fn parse_startup_broadcast_rejects_unknown_message_type() {
        let raw =
            create_signed_message(r#"{"type":"Heartbeat","payload":{}}"#, &secret(TEST_SECRET));
        assert!(parse_startup_broadcast(&raw, peer_addr()).is_none());
    }

    // ---------------------------------------------------------------
    // End-to-end packet handling: status marking + override persistence
    // ---------------------------------------------------------------

    #[tokio::test]
    async fn startup_packet_matching_config_marks_host_online_without_override() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], false).await;
        let mut events = state.host_actor.subscribe_events();

        let startup = startup_broadcast("srv", "127.0.0.1", 9000);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;

        let event = events.recv().await.unwrap();
        assert_eq!(event.host, "srv");
        let HostEventType::StateChanged {
            from,
            to,
            coordinator_initiated,
        } = event.event
        else {
            panic!("expected StateChanged, got {:?}", event.event);
        };
        assert_eq!((from, to), (HostState::Offline, HostState::Online));
        assert!(!coordinator_initiated);
        assert_eq!(state.host_actor.get_current_state("srv"), HostState::Online);

        // Address matches config: no override is stored.
        assert!(state.host_overrides.read().await.is_empty());

        // Install info is captured from the broadcast.
        let info = state.host_install_info.read().await;
        let install = info.get("srv").expect("install info recorded");
        assert_eq!(install.agent_version.as_deref(), Some("agent-1.2.3"));
        assert_eq!(install.init_system, Some(InitSystem::Systemd));
        assert_eq!(install.os, Some(OsType::Linux));
    }

    #[tokio::test]
    async fn startup_packet_mismatched_address_stores_override_in_memory_and_db() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], true).await;

        let startup = startup_broadcast("srv", "10.0.0.5", 9001);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;

        let overrides = state.host_overrides.read().await;
        let o = overrides.get("srv").expect("memory override stored");
        assert_eq!(o.ip, "10.0.0.5");
        assert_eq!(o.port, 9001);
        drop(overrides);

        let pool = state.db_pool.as_ref().unwrap();
        let persisted = db::load_host_ip_overrides(pool).await.unwrap();
        let o = persisted.get("srv").expect("db override persisted");
        assert_eq!(o.ip, "10.0.0.5");
        assert_eq!(o.port, 9001);
    }

    #[tokio::test]
    async fn startup_packet_mismatched_address_stores_memory_override_without_db() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], false).await;

        let startup = startup_broadcast("srv", "10.0.0.5", 9001);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;

        let overrides = state.host_overrides.read().await;
        let o = overrides.get("srv").expect("memory override stored");
        assert_eq!(o.ip, "10.0.0.5");
        assert_eq!(o.port, 9001);
    }

    #[tokio::test]
    async fn startup_packet_matching_config_clears_existing_override() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], true).await;
        let pool = state.db_pool.as_ref().unwrap().clone();

        // Seed a stale override left over from a previous boot.
        state.host_overrides.write().await.insert(
            "srv".to_string(),
            db::HostOverride {
                ip: "10.0.0.5".to_string(),
                port: 9001,
            },
        );
        db::upsert_host_ip_override(&pool, "srv", "10.0.0.5", 9001)
            .await
            .unwrap();
        assert!(
            db::load_host_ip_overrides(&pool)
                .await
                .unwrap()
                .contains_key("srv"),
            "seed failed"
        );

        // Agent reports the configured address again.
        let startup = startup_broadcast("srv", "127.0.0.1", 9000);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;

        assert!(
            state.host_overrides.read().await.is_empty(),
            "memory override should be cleared"
        );
        assert!(
            !db::load_host_ip_overrides(&pool)
                .await
                .unwrap()
                .contains_key("srv"),
            "db override should be deleted"
        );
    }

    #[tokio::test]
    async fn startup_packet_with_invalid_agent_ip_skips_override_but_marks_online() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], true).await;
        let mut events = state.host_actor.subscribe_events();

        let startup = startup_broadcast("srv", "not-an-ip", 9001);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;

        // The host is still trusted (HMAC valid) and marked Online.
        let event = events.recv().await.unwrap();
        assert!(
            matches!(
                event.event,
                HostEventType::StateChanged {
                    to: HostState::Online,
                    ..
                }
            ),
            "unexpected event: {:?}",
            event.event
        );

        // But the bogus address must not be persisted as an override.
        assert!(state.host_overrides.read().await.is_empty());
        let pool = state.db_pool.as_ref().unwrap();
        assert!(db::load_host_ip_overrides(pool).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn startup_packet_for_unknown_host_is_ignored() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], false).await;
        let mut events = state.host_actor.subscribe_events();

        let startup = startup_broadcast("ghost", "10.0.0.9", 9001);
        let raw = signed_packet(&startup, &secret(TEST_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;
        yield_now().await;

        assert!(events.try_recv().is_err(), "no event expected");
        assert_eq!(
            state.host_actor.get_current_state("ghost"),
            HostState::Offline
        );
        assert!(state.host_overrides.read().await.is_empty());
        assert!(state.host_install_info.read().await.is_empty());
    }

    #[tokio::test]
    async fn startup_packet_with_bad_hmac_is_ignored() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], false).await;
        let mut events = state.host_actor.subscribe_events();

        // Correctly framed and parseable, but signed with the wrong secret.
        let startup = startup_broadcast("srv", "10.0.0.5", 9001);
        let raw = signed_packet(&startup, &secret(OTHER_SECRET));
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;
        yield_now().await;

        assert!(events.try_recv().is_err(), "no event expected");
        assert_eq!(
            state.host_actor.get_current_state("srv"),
            HostState::Offline
        );
        assert!(state.host_overrides.read().await.is_empty());
        assert!(state.host_install_info.read().await.is_empty());
    }

    #[tokio::test]
    async fn startup_packet_with_stale_timestamp_is_ignored() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], false).await;
        let mut events = state.host_actor.subscribe_events();

        let startup = startup_broadcast("srv", "127.0.0.1", 9000);
        let raw = signed_packet_at(&startup, &secret(TEST_SECRET), unix_time_seconds() - 120);
        handle_startup_packet(raw.as_bytes(), peer_addr(), &state).await;
        yield_now().await;

        assert!(events.try_recv().is_err(), "no event expected");
        assert_eq!(
            state.host_actor.get_current_state("srv"),
            HostState::Offline
        );
        assert!(state.host_overrides.read().await.is_empty());
        assert!(state.host_install_info.read().await.is_empty());
    }

    #[tokio::test]
    async fn startup_packet_non_utf8_is_ignored() {
        let state = make_startup_state(&[("srv", "127.0.0.1", 9000)], false).await;
        let mut events = state.host_actor.subscribe_events();

        handle_startup_packet(&[0xff, 0xfe, 0x00], peer_addr(), &state).await;
        yield_now().await;

        assert!(events.try_recv().is_err(), "no event expected");
        assert_eq!(
            state.host_actor.get_current_state("srv"),
            HostState::Offline
        );
        assert!(state.host_overrides.read().await.is_empty());
    }
}
