//! Demo service: serves the `WebUI` with simulated data.
//!
//! # Intended use
//!
//! **Internal tooling.** This subcommand exists for two consumers:
//! `scripts/build-gh-pages.sh`, which exports a static copy to GitHub Pages, and
//! `frontend/tests/global-setup.ts`, which runs it for the Playwright suite.
use alloc::sync::Arc;
use std::{collections::HashMap, path};

use axum::{
    Router,
    extract::State,
    http::Response as HttpResponse,
    response::{IntoResponse as _, Redirect, Response},
    routing::get,
};
use tokio::{
    net::TcpListener,
    sync::{broadcast, watch},
};
use tracing::info;

use crate::{
    app::{
        AppState, HostActorHandle, LeaseMap, LeaseStore, OperationFailureStore, RwMap,
        shutdown_signal,
    },
    config::{AuthConfig, ControllerConfig, RuntimeConfig},
    http::{
        assets::{UiMode, render_ui_html},
        auth,
        server::router::create_app_router,
    },
};

/// The state a demo server runs with: no config file, no hosts, no database.
async fn demo_app_state() -> AppState {
    let hoststatus = HostActorHandle::spawn(HashMap::new());

    AppState {
        config_path: path::PathBuf::from("demo"),
        config_rx: watch::channel(Arc::new(ControllerConfig::default())).1,
        host_actor: hoststatus,
        ws_tx: broadcast::channel(1).0,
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
        db_pool: None,
        vapid_key: None,
        operation_failures: OperationFailureStore::new(HashMap::new()).0,
        online_since: RwMap::default(),
        latest_release: Arc::default(),
    }
}

/// Serve the demo app under `prefix`, and only there.
/// That is required because Github Pages hosts at <user>.github.io/<project>, so includes a subpath.
///
/// `prefix` is the validated mount from `parse_demo_subpath`
/// (`coordinator/src/cli.rs`), used verbatim: the frontend reads the same string
/// out of the data island and prefixes every href with it.
///
/// `nest` removes the prefix while matching.
///
/// The document root is *not* mounted. A visit
/// to the bare origin redirects onto the mount so the live server stays
/// browsable, and anything else outside it is a 404.
fn demo_router(prefix: &str, app_state: AppState) -> Router {
    // The SPA handler for any unmatched prefixed path: the shell, carrying the
    // mount in its data island.
    let serve_demo_ui = {
        let subpath = prefix.to_owned();
        move |_: AppState| demo_shell_response(&subpath)
    };
    let mounted = create_app_router(&app_state, serve_demo_ui).with_state(app_state);

    // `nest` registers `/prefix` and `/prefix/*`, but a request for `/prefix/`
    // strips to an *empty* remainder that matches no route — so the mount's own
    // trailing-slash form has to be added next to the nested app. Without it
    // `/shuthost/` is a 404 while `/shuthost` and `/shuthost/hosts` work.
    let mount_root = Router::new()
        .route(&format!("{prefix}/"), get(demo_shell))
        .with_state(prefix.to_owned());

    let origin_redirect = Router::new()
        .route("/", get(origin_to_mount))
        .with_state(format!("{prefix}/"));

    origin_redirect
        .merge(mount_root)
        .merge(Router::new().nest(prefix, mounted))
}

/// The shell the demo serves for a client-side route.
fn demo_shell_response(subpath: &str) -> Response {
    let html = render_ui_html(&UiMode::Demo { subpath });
    HttpResponse::builder()
        .header("Content-Type", "text/html")
        .body(html)
        .expect("failed to build HTTP response")
        .into_response()
}

async fn demo_shell(State(subpath): State<String>) -> Response {
    demo_shell_response(&subpath)
}

async fn origin_to_mount(State(destination): State<String>) -> Redirect {
    // Temporary: the mount is per-invocation configuration, so a shared origin
    // must not cache where this one lives.
    Redirect::temporary(&destination)
}

/// Run the demo service on the specified port and bind address.
///
/// # Panics
///
/// Panics if the TCP listener cannot be bound to the specified address.
pub(crate) async fn run_demo_service(port: u16, bind: &str, subpath: &str) {
    let addr = format!("{bind}:{port}");
    info!("Starting demo service on http://{addr} mounted at {subpath}");

    let app = demo_router(subpath, demo_app_state().await);

    let listener = TcpListener::bind(&addr)
        .await
        .expect("Failed to bind address");
    axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Demo server failed");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Command};
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
        response::Response,
    };
    use clap::Parser as _;
    use tower::ServiceExt as _;

    /// Send one request through a demo server built for `subpath`.
    async fn serve(subpath: &str, uri: &str) -> Response {
        let request = Request::builder()
            .uri(uri)
            .body(Body::empty())
            .expect("a path-only GET is always a valid request");
        demo_router(subpath, demo_app_state().await)
            .oneshot(request)
            .await
            .expect("the demo router never errors")
    }

    fn content_type(resp: &Response) -> String {
        resp.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    }

    async fn body_text(resp: Response) -> String {
        let bytes = to_bytes(resp.into_body(), usize::MAX)
            .await
            .expect("body read");
        String::from_utf8(bytes.to_vec()).expect("assets are UTF-8")
    }

    /// The CLI is the single point of truth for the mount spelling: it accepts
    /// only the canonical form, so the server and the frontend's href prefix can
    /// never disagree, and no normalizing code has to be mirrored in TypeScript.
    #[test]
    fn cli_accepts_canonical_subpaths() {
        for raw in ["/shuthost", "/release/v1", "/_a-b1c_", "/nightly_main"] {
            let parsed = Cli::try_parse_from(["shuthost_coordinator", "demo-service", raw]);
            match parsed {
                Ok(cli) => match cli.command {
                    Command::DemoService { subpath, .. } => {
                        assert_eq!(subpath, raw, "`{raw}` must be used verbatim");
                    }
                    other => panic!("expected demo-service, got {other:?}"),
                },
                Err(err) => panic!("`{raw}` must be accepted: {err}"),
            }
        }
    }

    #[test]
    fn cli_rejects_every_other_spelling() {
        let rejected = [
            "/",              // the mount cannot be the whole origin
            "",               // empty
            "shuthost",       // no leading slash
            "//shuthost",     // empty leading segment
            "/shu//thost",    // empty interior segment
            "/shuthost/",     // trailing slash
            "/shu thost",     // space
            "/shuthost?x=1",  // query syntax
            "/chat/猫",       // non-ASCII
            "/a.b",           // dot: not in the segment alphabet
            "/shuthost#frag", // fragment syntax
        ];
        for raw in rejected {
            let result = Cli::try_parse_from(["shuthost_coordinator", "demo-service", raw]);
            assert!(
                result.is_err(),
                "`{raw}` must be rejected at the CLI, not repaired"
            );
        }
    }

    /// The mount must serve `/api/*`. Before it was honoured this fell through to
    /// the SPA shell, which surfaced as About's "Failed to load dependencies:
    /// Unexpected token '<'" — the shell parsed as no JSON at all.
    #[tokio::test]
    async fn mount_serves_the_api_under_its_prefix() {
        let resp = serve("/demo-subpath", "/demo-subpath/api/dependency-data.json").await;

        assert_eq!(resp.status(), StatusCode::OK);
        let ty = content_type(&resp);
        assert!(
            ty.starts_with("application/json"),
            "prefixed API route must return JSON, got `{ty}`"
        );
        serde_json::from_str::<serde_json::Value>(&body_text(resp).await)
            .expect("prefixed API route must return valid JSON");
    }

    /// …and the same for assets, which surfaced as the header logo coming back
    /// as the HTML shell (`text/html`, 200) instead of an image.
    #[tokio::test]
    async fn mount_serves_assets_under_its_prefix() {
        let resp = serve("/demo-subpath", "/demo-subpath/sw.js").await;

        assert_eq!(resp.status(), StatusCode::OK);
        let ty = content_type(&resp);
        assert!(
            ty.contains("javascript"),
            "prefixed service worker must be script, got `{ty}`"
        );
    }

    /// A visit to the bare origin lands the browser on the mount, so the live
    /// server stays browsable without anyone having to know the prefix. The
    /// redirect target must itself resolve — asserting only the `Location`
    /// header would have passed while `/shuthost/` 404'd.
    #[tokio::test]
    async fn origin_redirects_to_the_mount() {
        let resp = serve("/demo-subpath", "/").await;

        assert_eq!(resp.status(), StatusCode::TEMPORARY_REDIRECT);
        let location = resp
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        assert_eq!(
            location, "/demo-subpath/",
            "the bare origin must point at the mount"
        );

        let landed = serve("/demo-subpath", &location).await;
        assert_eq!(
            landed.status(),
            StatusCode::OK,
            "the origin redirect must land somewhere that serves"
        );
        assert!(content_type(&landed).starts_with("text/html"));
    }

    /// Unmatched prefixed paths are client-side routes, so they still get the
    /// shell. The shell is where the mount has to show up twice: in the data
    /// island the frontend reads, and substituted into every URL the template
    /// and the prerendered body carry.
    #[tokio::test]
    async fn mount_serves_a_fully_resolved_shell_for_client_side_routes() {
        let resp = serve("/demo-subpath", "/demo-subpath/hosts").await;

        assert_eq!(resp.status(), StatusCode::OK);
        assert!(
            content_type(&resp).starts_with("text/html"),
            "a client-side route must get the shell"
        );
        let html = body_text(resp).await;
        assert!(
            html.contains(r#""demoSubpath":"/demo-subpath""#),
            "the shell must advertise the mount the CLI was given"
        );
        assert!(
            !html.contains("{ base_url }"),
            "every base-URL token must be substituted, or the export ships \
             links that resolve against the origin root"
        );
        assert!(
            html.contains("src=\"/demo-subpath/app."),
            "the entry script must be referenced under the mount"
        );
        assert!(
            html.contains("href=\"/demo-subpath/about\""),
            "the prerendered body links must carry the mount too"
        );
    }
}
