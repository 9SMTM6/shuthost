//! Configuration data types and structures for the coordinator.
//!
//! This module contains all the data structures used for configuration,
//! including host, client, server, TLS, and authentication settings.

use alloc::sync::Arc;
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
};

use reqwest::Method;
use secrecy::{ExposeSecret as _, SecretString};
use serde::{Deserialize, de};

/// Action to execute as a pre-startup or post-shutdown hook.
///
/// `deny_unknown_fields` lives here (rather than on [`HookConfig`]) because serde
/// cannot combine it with the `flatten` in `HookConfig`. It still catches typos in
/// `HookConfig`'s own keys (e.g. `delay_sec`), but the error message lists the
/// expected *action* fields, not `delay_secs`/`timeout_secs` — a known limitation.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum HookAction {
    /// Directly execute a program with arguments — no shell involved.
    Exec {
        /// The program to execute (path or name resolvable via `PATH`).
        program: String,
        /// Arguments to pass to the program.
        #[serde(default)]
        args: Vec<String>,
    },
    /// Send an HTTP request. See the example config for timing caveats with pre-startup hooks.
    Http {
        /// The URL to send the request to.
        url: reqwest::Url,
        /// HTTP method. Defaults to `POST` when omitted.
        /// Validated at parse time — an invalid method string is a configuration error.
        #[serde(default = "POST", deserialize_with = "deserialize_http_method")]
        method: Method,
        /// Optional request body sent as a raw string.
        #[serde(default)]
        body: Option<String>,
    },
}

/// Configuration for a single pre-startup or post-shutdown hook.
///
/// Note: because the action is flattened in, this struct cannot use
/// `deny_unknown_fields` itself; see [`HookAction`] for how unknown keys are
/// still rejected (with a slightly misleading hint about expected keys).
#[derive(Debug, Deserialize, Clone, PartialEq)]
pub(crate) struct HookConfig {
    /// The action to execute.
    #[serde(flatten)]
    pub action: HookAction,
    /// Optional delay in seconds before executing the hook.
    #[serde(default)]
    pub delay_secs: u64,
    /// Timeout in seconds for this hook.
    #[serde(default = "default_hook_timeout_secs")]
    pub timeout_secs: u64,
}

#[expect(non_snake_case, reason = "Used as serde(default)")]
const fn POST() -> Method {
    Method::POST
}

/// Deserializes an optional HTTP method string, validating it at parse time.
fn deserialize_http_method<'de, D>(de: D) -> Result<reqwest::Method, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(de)?;
    reqwest::Method::from_bytes(s.as_bytes()).map_err(de::Error::custom)
}

const fn default_hook_timeout_secs() -> u64 {
    30
}

/// Represents a configured host entry with network and security parameters.
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Host {
    /// IP address of the host agent.
    pub ip: String,
    /// MAC address of the host agent's network interface, required for WOL.
    /// There is an undocumented feature where setting this to disableWOL disables waking per WOL.
    /// In the future we may offer alternative wake options, then this will be documented,
    /// as of now this is primarily for tests
    pub mac: String,
    /// TCP port the host agent listens on.
    pub port: u16,
    /// Shared secret for HMAC authentication.
    pub shared_secret: Arc<SecretString>,
    /// When `true`, the coordinator will periodically enforce the desired host state
    /// (derived from the current lease set) by sending wake or shutdown commands even
    /// if no lease change occurred.  Defaults to `false` (edge-triggered only).
    #[serde(default)]
    pub enforce_state: bool,
    /// Maximum seconds to wait for the host to come online after sending `WoL` packets.
    /// When `None`, the runtime-configured default wake timeout is used.
    #[serde(default)]
    pub wake_timeout_secs: Option<u64>,
    /// Maximum seconds to wait for the host to go offline after sending a shutdown command.
    /// When `None`, the runtime-configured default shutdown timeout is used.
    #[serde(default)]
    pub shutdown_timeout_secs: Option<u64>,
    /// Optional hook to execute before sending the wake-on-LAN packet.
    #[serde(default)]
    pub pre_startup: Option<HookConfig>,
    /// Optional hook to execute after the host is confirmed offline.
    #[serde(default)]
    pub post_shutdown: Option<HookConfig>,
}

impl PartialEq for Host {
    fn eq(&self, other: &Self) -> bool {
        self.ip == other.ip
            && self.mac == other.mac
            && self.port == other.port
            && self.enforce_state == other.enforce_state
            && self.wake_timeout_secs == other.wake_timeout_secs
            && self.shutdown_timeout_secs == other.shutdown_timeout_secs
            && self.shared_secret.expose_secret() == other.shared_secret.expose_secret()
            && self.pre_startup == other.pre_startup
            && self.post_shutdown == other.post_shutdown
    }
}

/// Configuration for a client with its shared secret.
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Client {
    /// Shared secret used for authenticating callbacks.
    pub shared_secret: Arc<SecretString>,
}

impl PartialEq for Client {
    fn eq(&self, other: &Self) -> bool {
        self.shared_secret.expose_secret() == other.shared_secret.expose_secret()
    }
}

/// Runtime tuning parameters for the coordinator.
///
/// These are read once at startup (restart required to change them).
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RuntimeConfig {
    /// Default seconds to wait for a host to come online after sending `WoL` packets.
    /// Can be overridden per host with `wake_timeout_secs`.
    pub default_wake_timeout_secs: u64,
    /// Default seconds to wait for a host to go offline after sending a shutdown command.
    /// Can be overridden per host with `shutdown_timeout_secs`.
    pub default_shutdown_timeout_secs: u64,
    /// Interval in seconds between background host-status poll cycles.
    pub status_poll_interval_secs: u64,
    /// Interval in milliseconds between state checks during a wake/shutdown transition.
    pub transition_poll_interval_ms: u64,
    /// Seconds a diverged enforced-host state must be stable before the enforcer
    /// re-triggers a wake / shutdown (prevents hammering during transitions).
    pub enforce_stabilization_threshold_secs: u64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            default_wake_timeout_secs: 120,
            default_shutdown_timeout_secs: 20,
            status_poll_interval_secs: 2,
            transition_poll_interval_ms: 200,
            enforce_stabilization_threshold_secs: 5,
        }
    }
}

/// HTTP server binding configuration section.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ServerConfig {
    /// TCP port for the web control service.
    pub port: u16,
    /// UDP port the coordinator listens on for agent startup broadcasts.
    pub broadcast_port: u16,
    /// Bind address for the HTTP listener.
    pub bind: String,
    /// Optional TLS configuration for serving HTTPS.
    pub tls: Option<TlsConfig>,
    /// Authentication configuration. When the `[server.auth]` table is absent
    /// (i.e. this is `None`), authentication is disabled. When present, it must
    /// configure exactly one auth mode; see [`ControllerConfig::validate`].
    pub auth: Option<AuthConfig>,
    /// Runtime tuning parameters (poll intervals, default timeouts, etc.).
    pub runtime: RuntimeConfig,
    /// When `false`, disables the periodic GitHub release check. Defaults to `true`.
    pub check_for_updates: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 8080,
            bind: "127.0.0.1".to_string(),
            broadcast_port: shuthost_common::DEFAULT_COORDINATOR_BROADCAST_PORT,
            tls: None,
            auth: None,
            runtime: RuntimeConfig::default(),
            check_for_updates: true,
        }
    }
}

/// TLS configuration for the HTTP server.
///
/// Paths in the config are interpreted relative to the config file when not absolute.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct TlsConfig {
    /// Optional path to a certificate PEM file. If present, enables TLS when paired with `key_path`.
    pub cert_path: String,

    /// Optional path to a private key PEM file. If present, enables TLS when paired with `cert_path`.
    pub key_path: String,

    /// When true (default), if no cert/key are provided a self-signed
    /// certificate will be generated and written next to the coordinator
    /// config so it persists across restarts.
    pub persist_self_signed: bool,
    /// Whether TLS is enabled. When false the server will serve plain HTTP even if the
    /// `tls` table is present. Defaults to true.
    pub enable: bool,
}

impl Default for TlsConfig {
    fn default() -> Self {
        Self {
            cert_path: "./tls_cert.pem".to_string(),
            key_path: "./tls_key.pem".to_string(),
            persist_self_signed: true,
            enable: true,
        }
    }
}

/// Configuration for an optional local `SQLite` database.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DbConfig {
    /// Path to the `SQLite` database file. Relative paths are resolved relative to the config file.
    pub path: String,
    /// Whether the local DB is enabled. When false the coordinator will act as if
    /// no DB is configured even if this table exists in the config file.
    pub enable: bool,
}

impl Default for DbConfig {
    fn default() -> Self {
        Self {
            path: "./shuthost.db".to_string(),
            enable: true,
        }
    }
}

/// Resolves a path to an absolute one.
///
/// If the path is absolute, returns it as-is. If relative, joins it with the
/// config file's parent directory and normalizes the result to remove redundant
/// components like `./`.
///
/// # Arguments
///
/// * `config_path` - Path to the config file
/// * `relative_path` - Path to resolve (may be absolute or relative)
///
/// # Returns
///
/// A normalized absolute path
pub fn resolve_config_relative_paths(config_path: &Path, relative_path: &str) -> PathBuf {
    let path = Path::new(relative_path);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else if relative_path == ":memory:" {
        // Special case: SQLite in-memory database path
        path.to_path_buf()
    } else {
        config_path
            .parent()
            .map_or_else(|| path.to_path_buf(), |d| d.join(path))
    };

    // Normalize the path to remove redundant ./ components
    // We can't use canonicalize() because the file might not exist yet
    normalize_path(&resolved)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        use Component as C;
        match component {
            C::Normal(c) => {
                result.push(c);
            }
            C::ParentDir => {
                result.pop();
            }
            C::CurDir => {
                // Skip current directory components
            }
            C::RootDir | C::Prefix(_) => {
                result.push(component);
            }
        }
    }
    result
}

/// Stored OIDC configuration. Keeping this around allows the runtime to
/// rebuild the client if discovery needs to be retried - e.g. on JWKS failure.
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct OidcConfig {
    pub issuer: String,
    #[serde(default = "default_oidc_client_id")]
    pub client_id: String,
    pub client_secret: Arc<SecretString>,
    #[serde(default = "default_oidc_scopes")]
    pub scopes: Vec<String>,
    /// Optional cookie signing key; see [`TokenAuthConfig::cookie_secret`].
    #[serde(default)]
    pub cookie_secret: Option<Arc<SecretString>>,
}

impl PartialEq for OidcConfig {
    fn eq(&self, other: &Self) -> bool {
        self.issuer == other.issuer
            && self.client_id == other.client_id
            && self.client_secret.expose_secret() == other.client_secret.expose_secret()
            && self.scopes == other.scopes
            && secret_eq(self.cookie_secret.as_ref(), other.cookie_secret.as_ref())
    }
}

/// Token authentication mode table (`[server.auth.token]`).
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct TokenAuthConfig {
    /// Static token. If omitted or `null`, a random token will be generated and
    /// logged on startup. The token persists across restarts when a database is
    /// configured, otherwise it's regenerated each startup.
    #[serde(default)]
    pub token: Option<Arc<SecretString>>,
    /// Optional base64-encoded cookie key (32 bytes) used for signing session
    /// cookies. If omitted, a random key is generated on startup and persisted
    /// to the database when one is available.
    ///
    /// This is only meaningful for the token and OIDC modes; external auth does
    /// not issue coordinator-owned cookies.
    #[serde(default)]
    pub cookie_secret: Option<Arc<SecretString>>,
}

impl PartialEq for TokenAuthConfig {
    fn eq(&self, other: &Self) -> bool {
        secret_eq(self.token.as_ref(), other.token.as_ref())
            && secret_eq(self.cookie_secret.as_ref(), other.cookie_secret.as_ref())
    }
}

/// External authentication mode table (`[server.auth.external]`).
///
/// Use when authentication is handled by a reverse proxy or external provider.
/// The coordinator will trust the proxy to authenticate requests; you must
/// configure the proxy to protect all routes except the listed exceptions.
///
/// This mode does not issue coordinator-owned cookies, so it has no
/// `cookie_secret`.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExternalAuthConfig {
    /// Records which set/level of exceptions the operator acknowledged;
    /// the UI will show a warning when this doesn't match the current
    /// expected version so operators can update their proxy rules.
    pub exceptions_version: u32,
}

/// Compares two optional secrets by their exposed values.
fn secret_eq(a: Option<&Arc<SecretString>>, b: Option<&Arc<SecretString>>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.expose_secret() == y.expose_secret(),
        (None, None) => true,
        _ => false,
    }
}

/// The resolved authentication mode for the Web UI, derived from the
/// `[server.auth]` tables by [`AuthConfig::mode`]. This is not deserialized
/// directly; the table names in the config file are the operator-facing names.
#[derive(Debug, Clone)]
pub(crate) enum AuthMode {
    /// Authentication is disabled. Internal marker for "no `[server.auth]` table
    /// was configured"; there is no way to write this mode in the config file.
    None,
    /// Simple token based auth. If token is not provided, a random token will be generated and logged on startup.
    /// The token persists across restarts when a database is configured, otherwise it's regenerated each startup.
    /// For security, the token is only logged during initial generation, not when loaded from database.
    Token { token: Option<Arc<SecretString>> },
    /// `OpenID` Connect login via authorization code flow
    Oidc(OidcConfig),
    /// External auth was configured (reverse proxy / external provider).
    External {
        /// Records which set/level of exceptions the operator acknowledged;
        /// the UI will show a warning when this doesn't match the current
        /// expected version so operators can update their proxy rules.
        exceptions_version: u32,
    },
}

impl PartialEq for AuthMode {
    fn eq(&self, other: &Self) -> bool {
        use AuthMode as AM;
        match (self, other) {
            (&AM::None, &AM::None) => true,
            (&AM::Token { token: ref t1 }, &AM::Token { token: ref t2 }) => {
                secret_eq(t1.as_ref(), t2.as_ref())
            }
            (&AM::Oidc(ref c1), &AM::Oidc(ref c2)) => c1 == c2,
            (
                &AM::External {
                    exceptions_version: v1,
                },
                &AM::External {
                    exceptions_version: v2,
                },
            ) => v1 == v2,
            _ => false,
        }
    }
}

// Defaults for OIDC fields used by serde(default = ...)
fn default_oidc_scopes() -> Vec<String> {
    vec!["openid".to_string(), "profile".to_string()]
}

fn default_oidc_client_id() -> String {
    "shuthost".to_string()
}

/// Authentication configuration (`[server.auth]` table).
///
/// Exactly one of the `token`, `oidc`, or `external` sub-tables may be present;
/// [`AuthConfig::mode`] rejects configurations with more than one, and
/// [`ControllerConfig::validate`] additionally rejects an empty `[server.auth]`
/// table.
#[derive(Debug, Deserialize, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuthConfig {
    /// Token-based authentication.
    #[serde(default)]
    pub token: Option<TokenAuthConfig>,
    /// OIDC authentication.
    #[serde(default)]
    pub oidc: Option<OidcConfig>,
    /// External (reverse proxy) authentication.
    #[serde(default)]
    pub external: Option<ExternalAuthConfig>,
}

impl AuthConfig {
    /// Resolves the configured authentication mode.
    ///
    /// Returns [`AuthMode::None`] when no mode table is present, which only
    /// happens when the `[server.auth]` table itself is absent — a present but
    /// empty table is rejected by [`ControllerConfig::validate`].
    ///
    /// # Errors
    ///
    /// Returns an error if more than one mode table is configured.
    pub(crate) fn mode(&self) -> eyre::Result<AuthMode> {
        let present = usize::from(self.token.is_some())
            + usize::from(self.oidc.is_some())
            + usize::from(self.external.is_some());
        eyre::ensure!(
            present <= 1,
            "[server.auth] configures more than one authentication mode; \
             token, oidc, and external are mutually exclusive"
        );
        Ok(if let Some(token) = self.token.as_ref() {
            AuthMode::Token {
                token: token.token.clone(),
            }
        } else if let Some(oidc) = self.oidc.as_ref() {
            AuthMode::Oidc(oidc.clone())
        } else if let Some(external) = self.external.as_ref() {
            AuthMode::External {
                exceptions_version: external.exceptions_version,
            }
        } else {
            AuthMode::None
        })
    }

    /// The `cookie_secret` configured in the active mode table, if any.
    pub(crate) fn cookie_secret(&self) -> Option<Arc<SecretString>> {
        if let Some(token) = self.token.as_ref() {
            return token.cookie_secret.clone();
        }
        if let Some(oidc) = self.oidc.as_ref() {
            return oidc.cookie_secret.clone();
        }
        None
    }
}

/// A simple (string) event filter that matches all hosts for that event type.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SimpleEventFilter {
    Unscheduled,
    OperationFailed,
}

pub(crate) type Hosts = Option<Vec<String>>;

/// A structured (table) event filter, allowing host scoping and carrying
/// extra data for event types that need it (e.g. `OnlineFor`).
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum StructuredEventFilter {
    Unscheduled {
        #[serde(default)]
        hosts: Hosts,
    },
    OperationFailed {
        #[serde(default)]
        hosts: Hosts,
    },
    OnlineFor {
        duration_secs: u64,
        #[serde(default)]
        hosts: Hosts,
    },
}

/// A webhook event filter — either a plain string (`"unscheduled"`) or an inline
/// table (`{ type = "online_for", duration_secs = 300 }`).
///
/// Serde tries `Simple` first (string match) and falls back to `Structured` (table).
/// Note: `#[serde(untagged)]` produces poor error messages on typos — even though
/// [`StructuredEventFilter`] uses `deny_unknown_fields`, an unknown key inside an
/// inline table surfaces only as "data did not match any variant of untagged enum
/// `WebhookEventFilter`". Acceptable for a config file where the operator can
/// inspect the file directly.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(untagged)]
pub(crate) enum WebhookEventFilter {
    /// Plain string shorthand for events that don't require extra data and match all hosts.
    Simple(SimpleEventFilter),
    /// Inline table, needed for `OnlineFor` or to scope by host.
    Structured(StructuredEventFilter),
}

/// Configuration for a single webhook endpoint.
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct WebhookConfig {
    /// The URL to POST notifications to.
    pub url: String,
    /// Which events to fire for.
    ///
    /// - Absent (`None`): fires for `unscheduled` and `operation_failed` events for all hosts.
    ///   `online_for` is never included by default — it must be listed explicitly.
    /// - Empty list: fires for nothing (effectively disables the webhook).
    /// - Non-empty list: fires only for the listed filters.
    #[serde(default)]
    pub events: Option<Vec<WebhookEventFilter>>,
    /// Optional extra HTTP headers (e.g. `Authorization = "Bearer token"`).
    #[serde(default)]
    pub headers: HashMap<String, Arc<SecretString>>,
    /// Optional shared secret. When set, each POST includes an
    /// `X-ShutHost-Signature: sha256=<hex>` header containing the HMAC-SHA256
    /// of the raw JSON body, signed with this secret.
    pub secret: Option<Arc<SecretString>>,
}

impl PartialEq for WebhookConfig {
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url
            && self.events == other.events
            && self.headers.len() == other.headers.len()
            && self.headers.iter().all(|(k, v)| {
                other
                    .headers
                    .get(k)
                    .is_some_and(|ov| ov.expose_secret() == v.expose_secret())
            })
            && match (self.secret.as_ref(), other.secret.as_ref()) {
                (Some(a), Some(b)) => a.expose_secret() == b.expose_secret(),
                (None, None) => true,
                _ => false,
            }
    }
}

/// Top-level notifications configuration block.
#[derive(Debug, Deserialize, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct NotificationsConfig {
    /// List of webhook endpoints to fire on notification events.
    pub webhooks: Vec<WebhookConfig>,
}

/// Root config structure for the coordinator, including server settings, hosts, and clients.
/// ```
#[derive(Debug, Deserialize, Default, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ControllerConfig {
    /// HTTP server binding configuration.
    pub server: ServerConfig,
    /// Map of host identifiers to host configurations.
    pub hosts: HashMap<String, Host>,
    /// Map of client identifiers to client configurations.
    pub clients: HashMap<String, Client>,
    /// Optional top-level database configuration. When omitted DB persistence is disabled.
    #[serde(default)]
    pub db: Option<DbConfig>,
    /// Notification delivery configuration (webhooks, etc.).
    #[serde(default)]
    pub notifications: NotificationsConfig,
}

impl ControllerConfig {
    /// Validates cross-field constraints that serde cannot express.
    ///
    /// Currently this checks the `[server.auth]` table: when present it must
    /// configure exactly one auth mode.
    ///
    /// # Errors
    ///
    /// Returns an error if the configuration violates one of these constraints.
    pub(crate) fn validate(&self) -> eyre::Result<()> {
        if let Some(auth) = self.server.auth.as_ref() {
            let mode = auth.mode()?;
            eyre::ensure!(
                !matches!(mode, AuthMode::None),
                "[server.auth] is present but declares no mode table; \
                 add exactly one of [server.auth.token], [server.auth.oidc], \
                 or [server.auth.external]"
            );
        }
        Ok(())
    }
}
