//! Integration tests for the real `app::run` event loop (plan 09-07).
//!
//! Unlike `integration_mock_session.rs` which feeds `AgentEvent`s directly
//! into `App::on_agent_event` under a manually-stepped draw loop, these
//! tests drive `app::run` end-to-end — the same function `run_interactive`
//! uses in production — with a **scripted crossterm event stream**.
//!
//! This exercises the full wiring the UAT test 8 blocker lives on:
//!
//! - `tokio::select!` arm dispatch
//! - `handle_ct_event` → `App::on_key`
//! - The `KeyEventKind` filter in `on_key` (primary suspect for the blocker)
//! - `Keymap::lookup` → `dispatch_action`
//! - `AppState::Finished` transition → loop break
//!
//! **Stream-closure caveat**: `app::run` treats end-of-stream (`reader.next()
//! → None`) as "terminal gone; wind down" and sets `AppState::Finished`. If
//! we hand `app::run` a `stream::iter(...)` that exhausts, every test would
//! trivially see `Finished` regardless of whether any key produced the
//! transition. To disambiguate key-driven quit from stream-closure quit we
//! drive events through an **mpsc-backed stream** that stays `Pending` after
//! the scripted keys, then rely on `cancel.cancel()` from a timeout to wind
//! down. `AppState::Finished` reached **before** cancel fires = key-driven.

use std::time::Duration;

use helios_core::event::AgentEvent;
use helios_tui::app::{App, AppState, run};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    Event as CtEvent, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers,
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_util::sync::CancellationToken;

/// Build a `KeyEvent` with the specified `kind` — the knob the blocker
/// hypothesis (H1) turns on.
fn key_kind(code: KeyCode, mods: KeyModifiers, kind: KeyEventKind) -> KeyEvent {
    KeyEvent {
        code,
        modifiers: mods,
        kind,
        state: KeyEventState::NONE,
    }
}

/// Outcome of a scripted-stream test.
struct Outcome {
    app: App,
    /// `true` iff `run` exited while the event stream was still Pending —
    /// meaning the quit came from an in-App state transition
    /// (keymap-driven), not from the stream closing.
    key_driven_quit: bool,
}

/// Drive `app::run` with a scripted event sequence behind an mpsc-backed
/// Stream that stays Pending after the scripted events. If `run` does not
/// reach `Finished` within 500 ms we trigger `cancel` and record
/// `key_driven_quit = false`.
async fn drive(events: Vec<CtEvent>) -> Outcome {
    let mut app = App::new();
    let backend = TestBackend::new(80, 24);
    let mut term = Terminal::new(backend).expect("terminal");
    let (_agent_tx, agent_rx) = mpsc::unbounded_channel::<AgentEvent>();
    let cancel = CancellationToken::new();

    let (ev_tx, ev_rx) = mpsc::unbounded_channel::<std::io::Result<CtEvent>>();
    for ev in events {
        ev_tx.send(Ok(ev)).expect("send event");
    }
    // Deliberately keep ev_tx alive — the stream must stay Pending after
    // the scripted events are drained, so that quit-via-keymap is
    // distinguishable from quit-via-stream-closure.
    let mut stream = UnboundedReceiverStream::new(ev_rx);

    let run_fut = run(&mut term, &mut app, &mut stream, agent_rx, cancel.clone());

    let quit_source = tokio::select! {
        res = run_fut => {
            res.expect("app::run returned error");
            // Stream is still open (ev_tx alive); cancel has not been called.
            // → Quit came from an in-App state transition.
            "keymap"
        }
        () = tokio::time::sleep(Duration::from_millis(500)) => {
            cancel.cancel();
            // Give the loop one tick to observe cancel.
            tokio::time::sleep(Duration::from_millis(50)).await;
            "cancel"
        }
    };

    // Keep ev_tx alive until after run_fut is dropped.
    drop(ev_tx);

    Outcome {
        app,
        key_driven_quit: quit_source == "keymap",
    }
}

/// Variant A (baseline sanity): `KeyEventKind::Press` Ctrl+C twice within
/// the 500 ms quit-latch window → `AppState::Finished` via keymap.
///
/// This MUST pass against current code; if it fails the stream plumbing
/// itself is broken.
#[tokio::test(flavor = "current_thread", start_paused = false)]
async fn ctrl_c_twice_press_quits() {
    let ev = CtEvent::Key(key_kind(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL,
        KeyEventKind::Press,
    ));
    let outcome = drive(vec![ev.clone(), ev]).await;
    assert!(
        outcome.key_driven_quit,
        "Ctrl+C × 2 (Press) must quit via keymap (not timeout-cancel); got cancel-path"
    );
    assert!(
        matches!(outcome.app.state, AppState::Finished),
        "app.state must be Finished; got {:?}",
        outcome.app.state
    );
}

/// Variant B (the RED gate for H1): `KeyEventKind::Repeat` Ctrl+C twice.
///
/// Crossterm delivers `Repeat` events on many terminals (kitty keyboard
/// protocol, Windows ConPTY, iTerm2 with certain configurations, and —
/// critically for our UAT blocker — potentially the reporter's terminal).
/// The current `on_key` gate `if ev.kind != KeyEventKind::Press { return; }`
/// drops every Repeat event, so the keymap never sees the Ctrl+C and the
/// app does NOT reach `Finished` via keymap — `drive` times out and we
/// observe `key_driven_quit == false`.
///
/// Once the Task 2 fix widens the gate to `Press | Repeat`, this test
/// passes. Until then, it FAILS — proving H1.
#[tokio::test(flavor = "current_thread", start_paused = false)]
async fn ctrl_c_twice_repeat_quits() {
    let ev = CtEvent::Key(key_kind(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL,
        KeyEventKind::Repeat,
    ));
    let outcome = drive(vec![ev.clone(), ev]).await;
    assert!(
        outcome.key_driven_quit,
        "Ctrl+C × 2 (Repeat) must quit via keymap once the KeyEventKind filter widens \
         to Press|Repeat; currently falls through to the timeout-cancel path → H1 confirmed"
    );
}

/// End-to-end dispatch through the real `on_key` → fall-through textarea
/// path + keymap `Submit` action: typing `h`, `i`, Enter should land a user
/// line "hi" in the transcript AND transition Idle → Streaming.
///
/// We do NOT assert quit path here — Enter→Submit does not quit. After the
/// 500 ms timeout + cancel we inspect the side-effects.
#[tokio::test(flavor = "current_thread", start_paused = false)]
async fn enter_submits_input_via_real_dispatch() {
    let events = vec![
        CtEvent::Key(key_kind(
            KeyCode::Char('h'),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
        CtEvent::Key(key_kind(
            KeyCode::Char('i'),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
        CtEvent::Key(key_kind(
            KeyCode::Enter,
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
    ];
    let outcome = drive(events).await;
    // Enter→Submit does not quit; we expect the cancel-path to exit.
    let has_user_hi = outcome.app.transcript.lines.iter().any(|l| {
        matches!(
            l,
            helios_tui::panes::transcript::TranscriptLine::User(t) if t == "hi"
        )
    });
    assert!(
        has_user_hi,
        "transcript must contain user line 'hi' after h/i/Enter; lines={:?}",
        outcome.app.transcript.lines
    );
}
