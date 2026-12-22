//! The apps that start with the session, as desktop entries in the XDG autostart folders. An
//! entry in the user's folder stands in for one of the same name in a system folder, so that
//! is where any change is written; system folders are only read.

use meridian_desktop::KeyFile;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const GROUP: &str = "Desktop Entry";

/// An app that can start with the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The file's name without `.desktop`, which names it across the folders.
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub enabled: bool,
    /// Whether the user's folder has it, so it can be changed without a copy.
    pub in_user_folder: bool,
    /// Whether a system folder has it too, so removing the user's copy would not remove it.
    pub in_system_folder: bool,
    path: PathBuf,
}

#[cfg(feature = "demo")]
impl Entry {
    pub fn demo(id: &str, name: &str, icon: &str, enabled: bool) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: Some(icon.to_owned()),
            enabled,
            in_user_folder: true,
            in_system_folder: false,
            path: PathBuf::new(),
        }
    }
}

fn user_config_dir() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

fn system_config_dirs() -> Vec<PathBuf> {
    let raw = env::var("XDG_CONFIG_DIRS").unwrap_or_default();
    let dirs: Vec<PathBuf> = raw
        .split(':')
        .filter(|entry| !entry.is_empty())
        .map(PathBuf::from)
        .collect();
    if dirs.is_empty() {
        vec![PathBuf::from("/etc/xdg")]
    } else {
        dirs
    }
}

fn user_data_dir() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
}

fn system_data_dirs() -> Vec<PathBuf> {
    let raw = env::var("XDG_DATA_DIRS").unwrap_or_default();
    let dirs: Vec<PathBuf> = raw
        .split(':')
        .filter(|entry| !entry.is_empty())
        .map(PathBuf::from)
        .collect();
    if dirs.is_empty() {
        vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]
    } else {
        dirs
    }
}

fn user_folder() -> Option<PathBuf> {
    Some(user_config_dir()?.join("autostart"))
}

/// The system folders, the least preferred first, as later ones take over from earlier ones.
fn system_folders() -> Vec<PathBuf> {
    system_config_dirs()
        .iter()
        .rev()
        .map(|folder| folder.join("autostart"))
        .collect()
}

/// The apps that start with this session, by name.
pub fn list() -> Vec<Entry> {
    let desktops: Vec<String> = env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .map(|desktops| {
            desktops
                .split(':')
                .filter(|d| !d.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let mut entries = gather(&system_folders(), user_folder().as_deref(), &desktops);
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

fn gather(system: &[PathBuf], user: Option<&Path>, desktops: &[String]) -> Vec<Entry> {
    let mut found: BTreeMap<String, Entry> = BTreeMap::new();
    for folder in system {
        read_folder(folder, false, desktops, &mut found);
    }
    if let Some(user) = user {
        read_folder(user, true, desktops, &mut found);
    }
    found.into_values().collect()
}

fn read_folder(
    folder: &Path,
    is_user: bool,
    desktops: &[String],
    found: &mut BTreeMap<String, Entry>,
) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let path = file.path();
        if path
            .extension()
            .is_none_or(|extension| extension != "desktop")
        {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let in_system_folder =
            !is_user || found.get(id).is_some_and(|entry| entry.in_system_folder);
        match read_entry(&path, id, desktops) {
            Some(mut entry) => {
                entry.in_user_folder = is_user;
                entry.in_system_folder = in_system_folder;
                found.insert(id.to_owned(), entry);
            }
            None => {
                found.remove(id);
            }
        }
    }
}

/// `None` where the file is no app for this desktop, which also takes it from the list where
/// it stands in for one in a system folder.
fn read_entry(path: &Path, id: &str, desktops: &[String]) -> Option<Entry> {
    let file = KeyFile::load(path).ok()?;
    if !file.has_group(GROUP) {
        return None;
    }
    let only = file.strings(GROUP, "OnlyShowIn").unwrap_or_default();
    let not = file.strings(GROUP, "NotShowIn").unwrap_or_default();
    if !applies_to(&only, &not, desktops) {
        return None;
    }
    let flag = |key: &str| file.boolean(GROUP, key);
    let name = file
        .locale_string(GROUP, "Name")
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| id.to_owned());
    Some(Entry {
        id: id.to_owned(),
        name,
        icon: file.string(GROUP, "Icon").filter(|icon| !icon.is_empty()),
        enabled: flag("Hidden") != Some(true) && flag("X-GNOME-Autostart-enabled") != Some(false),
        in_user_folder: false,
        in_system_folder: false,
        path: path.to_owned(),
    })
}

fn applies_to(only: &[String], not: &[String], desktops: &[String]) -> bool {
    let named = |list: &[String]| desktops.iter().any(|desktop| list.contains(desktop));
    !named(not) && (only.is_empty() || named(only))
}

/// Has the app start with the session, or not, in the user's folder.
pub fn set_enabled(entry: &Entry, enabled: bool) -> io::Result<()> {
    let folder = user_folder().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "HOME or XDG_CONFIG_HOME is not set",
        )
    })?;
    set_enabled_in(entry, enabled, &folder)
}

fn set_enabled_in(entry: &Entry, enabled: bool, user: &Path) -> io::Result<()> {
    let mut file = KeyFile::load(&entry.path)?;
    file.set_boolean(GROUP, "Hidden", !enabled);
    if enabled && file.raw(GROUP, "X-GNOME-Autostart-enabled", None).is_some() {
        file.set_boolean(GROUP, "X-GNOME-Autostart-enabled", true);
    }
    save(&file, user, &entry.id)
}

/// Has an installed app start with the session, by the name of its desktop file.
pub fn add(desktop_id: &str) -> io::Result<()> {
    let user = user_folder().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "HOME or XDG_CONFIG_HOME is not set",
        )
    })?;
    let mut folders: Vec<PathBuf> = user_data_dir().into_iter().collect();
    folders.extend(system_data_dirs());
    let source = folders
        .iter()
        .map(|folder| folder.join("applications").join(desktop_id))
        .find(|path| path.is_file());
    let Some(source) = source else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no desktop file for {desktop_id}"),
        ));
    };
    let file = KeyFile::load(&source)?;
    save(&file, &user, desktop_id.trim_end_matches(".desktop"))
}

fn save(file: &KeyFile, folder: &Path, id: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    file.save(&folder.join(format!("{id}.desktop")))
}

/// Takes the app from the user's folder.
pub fn remove(entry: &Entry) -> io::Result<()> {
    fs::remove_file(&entry.path)
}

/// The service systemd makes of an entry where the session is started by it; a dash in the id
/// is escaped, like any character a unit's instance name cannot hold.
pub fn unit_of(id: &str) -> String {
    let mut escaped = String::new();
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':') {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("\\x{byte:02x}"));
        }
    }
    format!("app-{escaped}@autostart.service")
}

#[cfg(test)]
mod tests {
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
            unit_of("io.github.meridian_de.locus-helper"),
            "app-io.github.meridian_de.locus\\x2dhelper@autostart.service"
        );
    }
}
