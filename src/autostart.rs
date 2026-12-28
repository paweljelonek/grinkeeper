//! Starts the app when the user logs in.

use std::io;
use std::path::{Path, PathBuf};

/// The program to start: the AppImage file itself if running from one.
fn program() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var_os("APPIMAGE") {
        return Ok(path.into());
    }
    std::env::current_exe()
}

#[cfg(unix)]
pub use file::Autostart;
#[cfg(windows)]
pub use registry::Autostart;

#[cfg(unix)]
mod file {
    use super::*;

    /// An entry file in the autostart directory of the desktop.
    #[derive(Debug, Clone)]
    pub struct Autostart {
        file: PathBuf,
        program: PathBuf,
    }

    impl Autostart {
        pub fn for_user() -> io::Result<Self> {
            #[cfg(target_os = "macos")]
            let dir = etcetera::home_dir()
                .map_err(io::Error::other)?
                .join("Library/LaunchAgents");
            #[cfg(not(target_os = "macos"))]
            let dir = {
                use etcetera::BaseStrategy;
                etcetera::base_strategy::choose_base_strategy()
                    .map_err(io::Error::other)?
                    .config_dir()
                    .join("autostart")
            };
            Ok(Self::new(&dir, program()?))
        }

        pub fn new(dir: &Path, program: PathBuf) -> Self {
            let extension = if cfg!(target_os = "macos") {
                "plist"
            } else {
                "desktop"
            };
            Self {
                file: dir.join(format!("{}.{extension}", crate::APP_ID)),
                program,
            }
        }

        pub fn is_enabled(&self) -> bool {
            self.file.exists()
        }

        pub fn set_enabled(&self, enabled: bool) -> io::Result<()> {
            if enabled {
                let program = self.program.to_str().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "program path is not UTF-8")
                })?;
                return crate::paths::write_atomic(&self.file, entry(program)?.as_bytes());
            }
            match std::fs::remove_file(&self.file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn entry(program: &str) -> io::Result<String> {
        // macOS runs downloaded apps from a random path until they are moved.
        if program.contains("/AppTranslocation/") {
            return Err(io::Error::other(
                "move Grinkeeper to the Applications folder first",
            ));
        }
        let program = program
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let id = crate::APP_ID;
        Ok(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{id}</string>
	<key>AssociatedBundleIdentifiers</key>
	<string>{id}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{program}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
        ))
    }

    #[cfg(not(target_os = "macos"))]
    fn entry(program: &str) -> io::Result<String> {
        if program.contains(['\n', '\r']) {
            return Err(io::Error::other("program path contains a line break"));
        }
        // Quoting rules of the Exec key, then those of string values.
        let mut quoted = String::new();
        for character in program.chars() {
            match character {
                '"' | '`' | '$' | '\\' => quoted.extend(['\\', character]),
                '%' => quoted.push_str("%%"),
                _ => quoted.push(character),
            }
        }
        let quoted = quoted.replace('\\', "\\\\");
        Ok(format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={}\n\
             Comment={}\n\
             Exec=\"{quoted}\"\n\
             Icon={}\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            crate::NAME,
            env!("CARGO_PKG_DESCRIPTION"),
            crate::APP_ID,
        ))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn special_characters_are_escaped() {
            #[cfg(target_os = "macos")]
            assert!(
                entry("/A & <B>/app")
                    .unwrap()
                    .contains("<string>/A &amp; &lt;B&gt;/app</string>")
            );
            #[cfg(not(target_os = "macos"))]
            assert!(
                entry(r#"/a b/$x"y\z%"#)
                    .unwrap()
                    .contains(r#"Exec="/a b/\\$x\\"y\\\\z%%""#)
            );
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn temporary_app_location_is_rejected() {
            assert!(entry("/private/var/x/AppTranslocation/1/d/Grinkeeper.app").is_err());
        }
    }
}

#[cfg(windows)]
mod registry {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    use super::*;

    /// A value in the `Run` key of the current user.
    #[derive(Debug, Clone)]
    pub struct Autostart {
        key: String,
        program: PathBuf,
    }

    impl Autostart {
        pub fn for_user() -> io::Result<Self> {
            Ok(Self::new(
                Path::new(r"Software\Microsoft\Windows\CurrentVersion\Run"),
                program()?,
            ))
        }

        pub fn new(key: &Path, program: PathBuf) -> Self {
            Self {
                key: key.to_string_lossy().into_owned(),
                program,
            }
        }

        pub fn is_enabled(&self) -> bool {
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(&self.key)
                .and_then(|key| key.get_value::<String, _>(crate::NAME))
                .is_ok()
        }

        pub fn set_enabled(&self, enabled: bool) -> io::Result<()> {
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(&self.key)?;
            if enabled {
                let command = format!("\"{}\"", self.program.display());
                return key.set_value(crate::NAME, &command);
            }
            match key.delete_value(crate::NAME) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        }
    }
}
