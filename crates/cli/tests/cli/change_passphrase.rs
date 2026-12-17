//! `deadbolt change-passphrase`: rewraps the device's passphrase slot from
//! locked or unlocked stores, always locks, and never exposes a passphrase.

use super::*;

const NEW: &str = "velvet-orbit-lantern";
const NEWER: &str = "silver-harbor-comet";

#[test]
fn a_locked_change_rewraps_the_store_and_requires_the_new_passphrase() {
    let a = Device::new();
    a.run(&["init", "--device-name", "alpha"]);
    new(
        &a,
        &[
            "login",
            "--name",
            "GitHub",
            "username=sam",
            "url=github.com",
            "password=hunter22",
        ],
    );
    a.run(&["lock"]);
    assert_eq!(a.state(), "locked");

    let out = a.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        "correct horse\nvelvet-orbit-lantern\n",
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "passphrase changed; locked\n"
    );
    assert_eq!(a.state(), "locked");

    // The old passphrase stops working; the new one unlocks and sees items.
    let old = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", PASSPHRASE));
    assert!(!old.status.success());
    assert!(String::from_utf8_lossy(&old.stderr).contains("wrong passphrase"));
    assert_eq!(a.state(), "locked");
    let fresh = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", NEW));
    assert!(
        fresh.status.success(),
        "{}",
        String::from_utf8_lossy(&fresh.stderr)
    );
    assert_eq!(String::from_utf8(fresh.stdout).unwrap(), "unlocked\n");
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");

    // Across a daemon stop and restart the new passphrase still works.
    a.run(&["lock"]);
    assert_eq!(a.run(&["debug", "daemon", "stop"]), "stopped\n");
    let old = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", PASSPHRASE));
    assert!(!old.status.success());
    assert!(String::from_utf8_lossy(&old.stderr).contains("wrong passphrase"));
    let fresh = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", NEW));
    assert!(
        fresh.status.success(),
        "{}",
        String::from_utf8_lossy(&fresh.stderr)
    );
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");
    a.run(&["lock"]);
}

#[test]
fn an_unlocked_change_accepts_files_or_stdin_and_always_locks() {
    let a = Device::new();
    a.run(&["init", "--device-name", "alpha"]);
    new(
        &a,
        &[
            "login",
            "--name",
            "GitHub",
            "username=sam",
            "url=github.com",
            "password=hunter22",
        ],
    );
    assert_eq!(a.state(), "unlocked");

    let old_path = a.path("old.txt");
    let new_path = a.path("new.txt");
    std::fs::write(&old_path, "correct horse\n").unwrap();
    std::fs::write(&new_path, format!("{NEW}\r\n")).unwrap();
    // Both files supplied: --passphrase-stdin skips stdin entirely (null here).
    let out = a.try_run(&[
        "--passphrase-stdin",
        "change-passphrase",
        "--current-passphrase-file",
        old_path.to_str().unwrap(),
        "--new-passphrase-file",
        new_path.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "passphrase changed; locked\n"
    );
    assert_eq!(a.state(), "locked");

    let fresh = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", NEW));
    assert!(
        fresh.status.success(),
        "{}",
        String::from_utf8_lossy(&fresh.stderr)
    );
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");

    // While unlocked, stdin supplies current on line 1 and new on line 2.
    let out = a.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        &format!("{NEW}\n{NEWER}\n"),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "passphrase changed; locked\n"
    );
    assert_eq!(a.state(), "locked");
    assert!(
        !a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", NEW))
            .status
            .success()
    );
    let fresh = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", NEWER));
    assert!(
        fresh.status.success(),
        "{}",
        String::from_utf8_lossy(&fresh.stderr)
    );
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");
    a.run(&["lock"]);
}

#[test]
fn a_wrong_current_passphrase_changes_nothing_locked_or_unlocked() {
    let a = Device::new();
    a.run(&["init", "--device-name", "alpha"]);
    new(
        &a,
        &[
            "login",
            "--name",
            "GitHub",
            "username=sam",
            "url=github.com",
            "password=hunter22",
        ],
    );
    assert_eq!(a.state(), "unlocked");

    let out = a.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        "not the passphrase\nvelvet-orbit-lantern\n",
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("wrong passphrase"));
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");

    a.run(&["lock"]);
    assert_eq!(a.state(), "locked");
    let out = a.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        "still wrong\nvelvet-orbit-lantern\n",
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("wrong passphrase"));
    assert_eq!(a.state(), "locked");

    // The old passphrase still unlocks and the item is still there.
    let fresh = a.output(a.cmd(&["unlock"]).env("DEADBOLT_PASSPHRASE", PASSPHRASE));
    assert!(
        fresh.status.success(),
        "{}",
        String::from_utf8_lossy(&fresh.stderr)
    );
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");
    a.run(&["lock"]);
}

#[test]
fn bad_new_passphrases_and_missing_input_fail_without_changing_state() {
    let a = Device::new();
    a.run(&["init", "--device-name", "alpha"]);
    new(
        &a,
        &[
            "login",
            "--name",
            "GitHub",
            "username=sam",
            "url=github.com",
            "password=hunter22",
        ],
    );

    let out = a.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        "correct horse\nshort\n",
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("at least 8 characters"));
    assert_eq!(a.state(), "unlocked");

    let out = a.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        "correct horse\n\n",
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot be empty"));
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");

    // No current passphrase and no terminal: names the ways to supply it.
    let out = a.output(
        a.cmd(&["change-passphrase"])
            .env_remove("DEADBOLT_PASSPHRASE"),
    );
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("DEADBOLT_PASSPHRASE"), "{err}");
    assert!(err.contains("--current-passphrase-file"), "{err}");
    assert!(err.contains("--passphrase-stdin"), "{err}");
    assert_eq!(a.state(), "unlocked");

    // DEADBOLT_PASSPHRASE supplies the current passphrase, but the new one
    // still needs a file, stdin, or a terminal.
    let out = a.try_run(&["change-passphrase"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--new-passphrase-file"), "{err}");
    assert!(err.contains("--passphrase-stdin"), "{err}");
    assert_eq!(a.state(), "unlocked");
    assert_eq!(a.run(&["get", "github"]), "hunter22\n");

    // A device that is not set up fails before reading any passphrase.
    let b = Device::new();
    let out = b.try_run_stdin(
        &["--passphrase-stdin", "change-passphrase"],
        "correct horse\nvelvet-orbit-lantern\n",
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not set up"));
}
