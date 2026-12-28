//! Input through the RemoteDesktop portal, used on GNOME and KDE.

use std::path::Path;

use ashpd::desktop::remote_desktop::{
    Axis, DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions,
};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use ashpd::zbus::block_on;

use super::wayland::KEY_LEFTSHIFT;
use crate::engine::BackendError;
use crate::paths::write_atomic;

pub struct Portal {
    proxy: RemoteDesktop,
    session: Session<RemoteDesktop>,
}

impl Portal {
    /// Asks the user for permission unless a saved token is still valid.
    pub fn connect(token_path: &Path) -> Result<Self, BackendError> {
        let old_token = std::fs::read_to_string(token_path).ok();
        let (portal, new_token) =
            block_on(Self::open(old_token.as_deref())).map_err(|error| match error {
                ashpd::Error::Response(ResponseError::Cancelled) => BackendError::Permanent(
                    "Permission to control the mouse and keyboard was denied".into(),
                ),
                ashpd::Error::PortalNotFound(_) => BackendError::Permanent(
                    "This Wayland desktop does not allow simulated input".into(),
                ),
                error => BackendError::Permanent(format!("Desktop portal error: {error}")),
            })?;
        // Each token works once, so the new one replaces it.
        if let Some(token) = new_token
            && let Err(error) = write_atomic(token_path, token.as_bytes())
        {
            eprintln!("cannot save the portal token: {error}");
        }
        Ok(portal)
    }

    async fn open(token: Option<&str>) -> ashpd::Result<(Self, Option<String>)> {
        // Lets the desktop show the app name. Older portals do not have it.
        if let Ok(id) = crate::APP_ID.parse() {
            let _ = ashpd::register_host_app(id).await;
        }
        let proxy = RemoteDesktop::new().await?;
        let session = proxy.create_session(Default::default()).await?;
        let options = SelectDevicesOptions::default()
            .set_devices(DeviceType::KEYBOARD | DeviceType::POINTER)
            .set_persist_mode(PersistMode::ExplicitlyRevoked)
            .set_restore_token(token);
        proxy.select_devices(&session, options).await?.response()?;
        let selected = proxy
            .start(&session, None, Default::default())
            .await?
            .response()?;
        let token = selected.restore_token().map(ToOwned::to_owned);
        Ok((Self { proxy, session }, token))
    }

    pub fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        block_on(self.proxy.notify_pointer_motion(
            &self.session,
            dx.into(),
            dy.into(),
            Default::default(),
        ))
        .map_err(ended)
    }

    pub fn scroll(&mut self) -> Result<(), BackendError> {
        block_on(self.proxy.notify_pointer_axis_discrete(
            &self.session,
            Axis::Vertical,
            2,
            Default::default(),
        ))
        .map_err(ended)
    }

    pub fn tap_shift(&mut self) -> Result<(), BackendError> {
        for state in [KeyState::Pressed, KeyState::Released] {
            block_on(self.proxy.notify_keyboard_keycode(
                &self.session,
                KEY_LEFTSHIFT as i32,
                state,
                Default::default(),
            ))
            .map_err(ended)?;
        }
        Ok(())
    }
}

/// The user can end the session from the desktop, which must pause the app
/// instead of asking for permission again.
fn ended(error: ashpd::Error) -> BackendError {
    BackendError::Permanent(format!("The desktop ended input control: {error}"))
}
