use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

fn write(folder: &Path, id: &str, lines: &str) {
    fs::create_dir_all(folder).unwrap();
    let text = format!("[Desktop Entry]\nType=Application\nExec=true\n{lines}\n");
    fs::write(folder.join(format!("{id}.desktop")), text).unwrap();
}

fn folders() -> (PathBuf, PathBuf, PathBuf) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = env::temp_dir().join(format!("locus-autostart-{}-{n}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    (root.join("system"), root.join("user"), root)
}

#[test]
fn the_users_folder_stands_in_for_a_system_one() {
    let (system, user, root) = folders();
    write(&system, "tray", "Name=Tray");
    write(&system, "agent", "Name=Agent");
    write(&user, "tray", "Name=Tray\nHidden=true");
    write(&user, "mine", "Name=Mine");
    let entries = gather(&[system], Some(&user), &[]);
    let tray = entries.iter().find(|entry| entry.id == "tray").unwrap();
    assert!(!tray.enabled && tray.in_user_folder && tray.in_system_folder);
    let agent = entries.iter().find(|entry| entry.id == "agent").unwrap();
    assert!(agent.enabled && !agent.in_user_folder && agent.in_system_folder);
    let mine = entries.iter().find(|entry| entry.id == "mine").unwrap();
    assert!(mine.in_user_folder && !mine.in_system_folder);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn turning_one_off_copies_it_and_leaves_the_system_folder_alone() {
    let (system, user, root) = folders();
    write(&system, "tray", "Name=Tray");
    let entries = gather(std::slice::from_ref(&system), Some(&user), &[]);
    set_enabled_in(&entries[0], false, &user).unwrap();
    let entries = gather(std::slice::from_ref(&system), Some(&user), &[]);
    assert!(!entries[0].enabled && entries[0].in_user_folder);
    assert!(
        !fs::read_to_string(system.join("tray.desktop"))
            .unwrap()
            .contains("Hidden")
    );
    set_enabled_in(&entries[0], true, &user).unwrap();
    assert!(gather(&[system], Some(&user), &[])[0].enabled);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn entries_for_other_desktops_are_left_out() {
    let here = ["Here".to_owned()];
    let there = ["There".to_owned()];
    assert!(applies_to(&[], &[], &here));
    assert!(applies_to(&here, &[], &here));
    assert!(!applies_to(&there, &[], &here));
    assert!(!applies_to(&[], &here, &here));
    assert!(applies_to(&[], &there, &here));
}

#[test]
fn unit_names_escape_dashes() {
    assert_eq!(
        unit_of("org.hexmoss.Locus-helper"),
        "app-org.hexmoss.Locus\\x2dhelper@autostart.service"
    );
}

#[test]
fn autostart_error_converts_from_io_and_displays() {
    let err = AutostartError::from(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "read-only config dir",
    ));
    let as_std: &dyn std::error::Error = &err;
    assert_eq!(as_std.to_string(), "read-only config dir");
}

#[test]
fn add_rejects_path_traversal_desktop_ids() {
    for bad in [
        "",
        ".",
        "..",
        "../evil.desktop",
        "sub/app.desktop",
        "sub\\app.desktop",
        "bad\0.desktop",
        ".desktop",
    ] {
        let err = add(bad).expect_err(&format!("expected InvalidInput for {bad:?}"));
        assert_eq!(
            err.kind(),
            io::ErrorKind::InvalidInput,
            "unexpected error kind for {bad:?}: {err:?}"
        );
    }
}

#[test]
fn remove_refuses_system_folder_entry() {
    let (system, _user, root) = folders();
    write(&system, "sysapp", "Name=SysApp");
    let path = system.join("sysapp.desktop");
    let entry = Entry {
        id: "sysapp".to_owned(),
        name: "SysApp".to_owned(),
        icon: None,
        enabled: true,
        in_user_folder: false,
        in_system_folder: true,
        path: path.clone(),
    };
    let err = remove(&entry).expect_err("system folder entry must not be removed");
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    assert!(path.exists(), "system desktop file must stay untouched");
    fs::remove_dir_all(root).unwrap();
}
