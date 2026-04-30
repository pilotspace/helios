#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-daemon` — background process providing cron schedules,
//! Telegram notifications, and `~/.helios/` git sync.
//!
//! # Architecture
//!
//! The daemon exposes a Unix socket at `~/.helios/daemon.sock` for
//! JSON-lines IPC with Helios Studio and other clients. It is registered
//! as a login item (launchd on macOS, systemd user unit on Linux) so it
//! survives Studio close and auto-starts at login.
//!
//! # Crate layout
//!
//! - [`config`] — `~/.helios/daemon.toml` loading and defaults.
//! - [`login_item`] — launchd / systemd / Task Scheduler self-registration.
//! - [`proto`] — JSON-lines wire protocol types and framing helpers.
//! - [`socket`] — Unix-socket listener, per-client handler, graceful shutdown.
//! - [`daemon`] — top-level startup / shutdown orchestration.

pub mod config;
pub mod daemon;
pub mod inbound_queue;
pub mod login_item;
pub mod proto;
pub mod schedule_loop;
pub mod scheduler;
pub mod socket;
pub mod sync;
pub mod telegram;
pub mod telegram_worker;

pub use config::DaemonConfig;
pub use daemon::Daemon;
pub use proto::{DaemonMessage, DaemonStatus};
pub use schedule_loop::run_schedule_loop;
pub use scheduler::{RecurringSchedule, ScheduleStore, SchedulerError, next_fire};
pub use socket::socket_path;
pub use sync::conflict::{ConflictError, MergeOutcome, pull_and_resolve};
pub use sync::repo::{
    RepoError, debounced_commit_loop, init_if_absent, push_via_cli, redact_pat_url,
};
pub use telegram::{BotInfo, TelegramError, load_token, store_token, validate_token};
