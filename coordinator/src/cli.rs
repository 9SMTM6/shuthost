//! Command-line interface definitions for the coordinator.
//!
//! This module contains the CLI argument parsing structures and enums
//! used by the main coordinator binary.

use std::env;

use crate::VERSION;
#[cfg(unix)]
use crate::install;
use clap::{Parser, Subcommand, ValueEnum};

pub const BINARY_NAME: &str = env!("CARGO_PKG_NAME");

/// Top-level command-line interface definition.
#[derive(Debug, Parser)]
#[command(name = BINARY_NAME)]
#[command(version = VERSION)]
#[command(about = env!("CARGO_PKG_DESCRIPTION"))]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Available subcommands for the coordinator.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Launch the control web service (`WebUI`) for managing hosts.
    ControlService(ServiceArgs),

    #[cfg(unix)]
    /// Install the coordinator service to start on boot.
    Install(install::Args),

    /// Serve the static demo `WebUI` (internal tooling — not a user-facing server).
    ///
    /// This exists for two consumers: `scripts/build-gh-pages.sh`, which exports a
    /// static copy to GitHub Pages, and the Playwright suite, which runs it to
    /// exercise the Demo Web UI.
    ///
    /// Run `control-service` for anything real.
    #[command(after_help = "SUBPATH is required; the app is served only under that prefix.")]
    DemoService {
        #[arg(long, default_value = "8080")]
        port: u16,
        #[arg(long, default_value = "0.0.0.0")]
        bind: String,
        /// Path prefix the demo is mounted at, e.g. "/shuthost".
        ///
        /// Must start with "/", use only [A-Za-z0-9_-] segments joined by single
        /// slashes, and carry no trailing slash.
        #[arg(value_parser = parse_demo_subpath)]
        subpath: String,
    },
}

/// Validate a `demo-service` mount prefix.
///
/// This is the single point of truth for the spelling. The frontend reads the
/// value back out of the data island and prefixes every href with it, so it
/// asserts this same shape rather than repairing it
/// (`sanitizeDemoSubpath` in `frontend/src/helpers/demo.ts`).
fn parse_demo_subpath(raw: &str) -> Result<String, String> {
    let Some(body) = raw.strip_prefix('/') else {
        return Err(format!("`{raw}` must start with `/`"));
    };

    if body.is_empty() {
        return Err(
            "the demo cannot mount at `/`: it is served only under the given prefix".to_owned(),
        );
    }

    let canonical = body.split('/').all(|segment| {
        !segment.is_empty()
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    });

    if canonical {
        return Ok(raw.to_owned());
    }

    Err(format!(
        "`{raw}` must be `/`-separated segments of [A-Za-z0-9_-], with no empty \
         segment and no trailing slash"
    ))
}

/// Arguments for the control service command.
#[derive(Debug, Parser)]
pub struct ServiceArgs {
    /// Path to the configuration file
    #[arg(
        short,
        long,
        env = "SHUTHOST_CONTROLLER_CONFIG_PATH",
        default_value = "shuthost_coordinator.toml"
    )]
    pub config: String,
    /// Optional override for the listen port (overrides port in config)
    #[arg(long)]
    pub port: Option<u16>,

    /// Optional override for the bind address (overrides bind in config)
    #[arg(long)]
    pub bind: Option<String>,

    /// Optional override for the UDP broadcast listen port (overrides `broadcast_port` in config)
    #[arg(long)]
    pub broadcast_port: Option<u16>,
    /// Logging format
    #[arg(long, value_enum, default_value_t = LogFormat::default())]
    pub log_format: LogFormat,
}

/// Available logging formats for console output.
#[derive(Clone, Copy, Debug, ValueEnum, Default)]
pub enum LogFormat {
    #[default]
    Compact,
    Json,
    Pretty,
}
