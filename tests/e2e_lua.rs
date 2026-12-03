//! A Hyprland configured in Lua (research.md R51).
//!
//! A `hyprland.lua` session evaluates every `dispatch` request as Lua and rejects the classic
//! `workspace 3` spelling, so each plan shape the daemon can send is driven once more here, against
//! a nested compositor started from the documented `hyprland.lua` bind lines. The scenarios are
//! the ordinary ones from `e2e_swap.rs` and `e2e_new_workspace.rs`; what is new is only the
//! configuration language, and the assertion that the daemon reported nothing going wrong.

mod e2e;

use std::time::Duration;

use e2e::clients;
use e2e::harness::{Daemon, Nested, Setup};
use e2e::keyboard::{KEY_LEFTALT, KEY_LEFTMETA, KEY_N, KEY_TAB, Keyboard};
use hypr_swap::actions::Command;
use hypr_swap::hypr::ipc::{FAULT_INJECTION_VAR, Syntax};

/// Long enough for the overlay to map and take keyboard focus between taps (see
/// `tests/e2e_switcher.rs`).
const SETTLE: Duration = Duration::from_millis(200);

/// The monitor the generated harness configuration always creates.
const PRIMARY: &str = "WAYLAND-1";

fn start() -> Nested {
    let nested = Nested::start_with(&Setup::documented().in_lua());
    assert_eq!(
        nested.ipc.detect_syntax().ok(),
        Some(Syntax::Lua),
        "the nested compositor was started from hyprland.lua"
    );
    nested
}

/// Move a workspace onto a monitor and leave it showing there, focused.
fn show(nested: &Nested, monitor: &str, workspace: i32) {
    nested.run(Command::FocusMonitor(monitor.to_owned()));
    nested.run(Command::FocusWorkspaceOnCurrentMonitor(workspace));
    nested.wait_until(&format!("{monitor} shows workspace {workspace}"), || {
        nested.active_workspace_on(monitor) == Some(workspace)
    });
}

/// Hold the switcher combination, tap once to open on the initial highlight, and release.
fn hold_tap_release(nested: &Nested, keyboard: &mut Keyboard) {
    keyboard.hold_with_taps(KEY_LEFTALT, KEY_TAB, 1, SETTLE);
    nested.wait_until("the overlay closes again", || {
        nested.overlay_monitors().is_empty()
    });
}

/// The daemon sent every command in a form the compositor accepted.
fn assert_no_errors(daemon: Daemon) {
    let stderr = daemon.stderr();
    assert!(!stderr.contains("ERROR"), "{stderr}");
}

#[test]
fn e2e_lua_activation_on_the_same_monitor() {
    // FR-009 under a Lua configuration: `workspace <id>` spelled as `hl.dsp.focus`.
    let nested = start();
    let _w1 = clients::spawn_on(&nested, 1, "on-1");
    let _w2 = clients::spawn_on(&nested, 2, "on-2");
    nested.run(Command::Workspace(1));
    nested.wait_until("the scenario starts on workspace 1", || {
        nested.active_workspace() == 1
    });

    let daemon = nested.start_daemon();
    let mut keyboard = Keyboard::attach(&nested.wayland_display);
    hold_tap_release(&nested, &mut keyboard);

    nested.wait_until("workspace 2 becomes active", || {
        nested.active_workspace() == 2
    });
    assert_no_errors(daemon);
}

#[test]
fn e2e_lua_swap_active_workspaces() {
    // FR-010 under a Lua configuration: `swapactiveworkspaces` and `focusmonitor`.
    let nested = start();
    let other = nested.add_headless_output();
    let _w1 = clients::spawn_on(&nested, 1, "on-1");
    show(&nested, &other, 2);
    let _w2 = clients::spawn(&nested, "on-2");
    show(&nested, PRIMARY, 1);

    let daemon = nested.start_daemon();
    let mut keyboard = Keyboard::attach(&nested.wayland_display);
    hold_tap_release(&nested, &mut keyboard);

    nested.wait_until("workspace 2 arrives on the primary monitor", || {
        nested.active_workspace_on(PRIMARY) == Some(2)
    });
    assert_eq!(nested.active_workspace_on(&other), Some(1));
    assert_eq!(nested.layout().focused.as_deref(), Some(PRIMARY));
    assert_no_errors(daemon);
}

#[test]
fn e2e_lua_swap_inactive_target() {
    // FR-010 under a Lua configuration: `moveworkspacetomonitor`, `focusmonitor` and
    // `focusworkspaceoncurrentmonitor`.
    let nested = start();
    let other = nested.add_headless_output();
    let _w1 = clients::spawn_on(&nested, 1, "on-1");
    show(&nested, &other, 3);
    let _w3 = clients::spawn(&nested, "on-3");
    show(&nested, &other, 2);
    let _w2 = clients::spawn(&nested, "on-2");
    show(&nested, PRIMARY, 1);

    let daemon = nested.start_daemon();
    let mut keyboard = Keyboard::attach(&nested.wayland_display);
    hold_tap_release(&nested, &mut keyboard);

    nested.wait_until("workspace 3 arrives on the primary monitor", || {
        nested.active_workspace_on(PRIMARY) == Some(3)
    });
    assert_eq!(nested.monitor_of(1).as_deref(), Some(other.as_str()));
    assert_eq!(nested.active_workspace_on(&other), Some(1));
    assert_eq!(nested.layout().focused.as_deref(), Some(PRIMARY));
    assert_no_errors(daemon);
}

#[test]
fn e2e_lua_rollback_on_failure() {
    // FR-013a/FR-013b under a Lua configuration: the rollback is the command list the reported
    // failure was about, so it has to be spelled for Lua too.
    let nested = start();
    let other = nested.add_headless_output();
    let _w1 = clients::spawn_on(&nested, 1, "on-1");
    show(&nested, &other, 3);
    let _w3 = clients::spawn(&nested, "on-3");
    show(&nested, &other, 2);
    let _w2 = clients::spawn(&nested, "on-2");
    show(&nested, PRIMARY, 1);
    let before = nested.layout();

    let daemon = nested.start_daemon_with_env(&[], &[(FAULT_INJECTION_VAR, "2")]);
    let mut keyboard = Keyboard::attach(&nested.wayland_display);
    hold_tap_release(&nested, &mut keyboard);

    nested.wait_until("the layout is restored", || nested.layout() == before);
    let stderr = daemon.stderr();
    assert!(stderr.contains("rolled back"), "{stderr}");
    assert!(!stderr.contains("rollback failed"), "{stderr}");
}

#[test]
fn e2e_lua_new_workspace() {
    // FR-020 under a Lua configuration: `focusworkspaceoncurrentmonitor` on a fresh number.
    let nested = start();
    let _w1 = clients::spawn_on(&nested, 1, "on-1");

    let daemon = nested.start_daemon();
    let mut keyboard = Keyboard::attach(&nested.wayland_display);
    keyboard.hold(KEY_LEFTMETA);
    keyboard.tap_while_held(KEY_N);
    keyboard.release(KEY_LEFTMETA);
    keyboard.settle();

    nested.wait_until("workspace 2 becomes active", || {
        nested.active_workspace() == 2
    });
    assert_no_errors(daemon);
}
