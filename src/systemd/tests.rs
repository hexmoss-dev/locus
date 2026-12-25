use super::*;

#[test]
fn templates_of_instances() {
    assert_eq!(template_of("getty@tty1.service"), "getty@.service");
    assert_eq!(template_of("sshd.service"), "sshd.service");
}

#[test]
fn add_usage_reads_only_matching_scope_memory() {
    let root = std::env::temp_dir().join(format!("locus-cgroup-{}", std::process::id()));
    let sys_svc = root.join("system.slice/sshd.service");
    let user_svc =
        root.join("user.slice/user-1000.slice/user@1000.service/app.slice/pipewire.service");
    fs::create_dir_all(&sys_svc).unwrap();
    fs::create_dir_all(&user_svc).unwrap();
    fs::write(sys_svc.join("memory.current"), "4096\n").unwrap();
    fs::write(user_svc.join("memory.current"), "8192\n").unwrap();

    let mut system_usage = HashMap::new();
    add_usage(&root, Scope::System, false, 0, &mut system_usage);
    assert_eq!(system_usage.get("sshd.service"), Some(&4096));
    assert!(!system_usage.contains_key("pipewire.service"));

    let mut user_usage = HashMap::new();
    add_usage(&root, Scope::User, false, 0, &mut user_usage);
    assert_eq!(user_usage.get("pipewire.service"), Some(&8192));
    assert!(!user_usage.contains_key("sshd.service"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn boot_parts_on_bare_metal_and_container() {
    let stamps = BootStamps {
        firmware: 5_000_000,
        loader: 2_000_000,
        userspace: 3_000_000,
        finish: 8_000_000,
    };
    let host = parts_of(stamps, false).unwrap();
    assert_eq!(host.firmware, Duration::from_secs(3));
    assert_eq!(host.loader, Duration::from_secs(2));
    assert_eq!(host.kernel, Duration::from_secs(3));
    assert_eq!(host.system, Duration::from_secs(5));

    let container = parts_of(stamps, true).unwrap();
    assert_eq!(container.firmware, Duration::ZERO);
    assert_eq!(container.kernel, Duration::ZERO);
    assert_eq!(container.system, Duration::from_secs(5));
}

#[test]
fn systemd_error_displays_details_and_converts_from_io() {
    let bus = SystemdError::Bus("bus unavailable".to_owned());
    let journal = SystemdError::from(io::Error::new(io::ErrorKind::NotFound, "no journalctl"));
    let errors: [&dyn std::error::Error; 2] = [&bus, &journal];
    assert_eq!(errors[0].to_string(), "bus unavailable");
    assert_eq!(errors[1].to_string(), "no journalctl");
    assert_eq!(journal, SystemdError::Journal("no journalctl".to_owned()));
}
