//! Per-user file locations.

use std::io;
use std::path::PathBuf;

use etcetera::BaseStrategy;

use crate::ipc::WindowKind;

#[derive(Debug, Clone)]
pub struct Paths {
    pub config: PathBuf,
    pub lock: PathBuf,
    /// Token that lets the Wayland portal skip the consent dialog.
    pub portal_token: PathBuf,
}

impl Paths {
    pub fn for_user() -> io::Result<Self> {
        let base = etcetera::base_strategy::choose_native_strategy()
            .map_err(|error| io::Error::new(io::ErrorKind::NotFound, error))?;
        #[cfg(target_os = "linux")]
        let (config, runtime) = (base.config_dir().join("grinkeeper"), base.runtime_dir());
        #[cfg(not(target_os = "linux"))]
        let (config, runtime) = (base.data_dir().join(crate::NAME), None::<PathBuf>);

        Ok(Self {
            lock: runtime
                .unwrap_or_else(|| config.clone())
                .join("grinkeeper.lock"),
            portal_token: config.join("portal-token"),
            config: config.join("config.json"),
        })
    }

    /// Where a window keeps its position.
    pub fn window(&self, kind: WindowKind) -> PathBuf {
        self.config.with_file_name(format!("window-{kind}.json"))
    }
}

/// Replaces `path` in one step, so readers never see a partial file.
///
/// The file is readable only by the current user.
pub fn write_atomic(path: &std::path::Path, content: &[u8]) -> io::Result<()> {
    use std::io::Write;

    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_has_its_own_file_next_to_the_config() {
        let paths = Paths {
            config: "dir/config.json".into(),
            lock: "lock".into(),
            portal_token: "token".into(),
        };
        let settings = paths.window(WindowKind::Settings);
        assert_eq!(settings, PathBuf::from("dir/window-settings.json"));
        assert_ne!(settings, paths.window(WindowKind::About));
    }
}
