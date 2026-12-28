//! Launch at login, in a temporary location.

use std::path::Path;

use grinkeeper::autostart::Autostart;

fn check(location: &Path) {
    let entry = Autostart::new(location, "/opt/My App/grinkeeper".into());
    assert!(!entry.is_enabled());
    entry.set_enabled(false).unwrap();
    entry.set_enabled(true).unwrap();
    assert!(entry.is_enabled());
    entry.set_enabled(true).unwrap();
    assert!(entry.is_enabled());
}

#[cfg(unix)]
#[test]
fn entry_file_is_created_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let location = dir.path().join("autostart");
    check(&location);

    let files: Vec<_> = std::fs::read_dir(&location)
        .unwrap()
        .map(|file| file.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    let content = std::fs::read_to_string(&files[0]).unwrap();
    assert!(content.contains("/opt/My App/grinkeeper"));

    let entry = Autostart::new(&location, "/bin/true".into());
    entry.set_enabled(false).unwrap();
    assert!(!files[0].exists());
}

#[cfg(target_os = "macos")]
#[test]
fn launch_agent_is_a_valid_property_list() {
    let dir = tempfile::tempdir().unwrap();
    let entry = Autostart::new(dir.path(), "/Apps & <Tools>/grinkeeper".into());
    entry.set_enabled(true).unwrap();
    let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
    let status = std::process::Command::new("plutil")
        .arg("-lint")
        .arg(file.unwrap().path())
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(windows)]
#[test]
fn registry_value_is_created_and_removed() {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let path = format!(r"Software\GrinkeeperTest{}", std::process::id());
    check(Path::new(&path));
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let key = user.open_subkey(&path).unwrap();
    let value: String = key.get_value("Grinkeeper").unwrap();
    assert_eq!(value, "\"/opt/My App/grinkeeper\"");

    let entry = Autostart::new(Path::new(&path), "x".into());
    entry.set_enabled(false).unwrap();
    assert!(!entry.is_enabled());
    user.delete_subkey_all(&path).unwrap();
}
