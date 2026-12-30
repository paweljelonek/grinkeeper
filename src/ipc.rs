//! Messages between the tray process and its windows: one JSON value per line.

use std::fmt;
use std::io::{self, BufRead, Write};
use std::str::FromStr;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::config::{Settings, Theme};
use crate::engine::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Settings,
    About,
}

impl fmt::Display for WindowKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Settings => "settings",
            Self::About => "about",
        })
    }
}

impl FromStr for WindowKind {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "settings" => Ok(Self::Settings),
            "about" => Ok(Self::About),
            _ => Err(format!("unknown window: {name}")),
        }
    }
}

/// Values edited in the settings window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Form {
    pub settings: Settings,
    pub launch_at_login: bool,
}

/// Sent to a window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToWindow {
    /// Always the first message to the settings window.
    Init {
        form: Form,
        status: Status,
    },
    Status(Status),
    /// Always the first message to the about window, sent again on a change.
    Theme(Theme),
    /// The user asked for a window that is already open.
    Show,
    /// Result of [`FromWindow::Save`]: an error text, or `None` on success.
    Saved(Option<String>),
}

/// Sent by a window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FromWindow {
    Toggle,
    Save(Form),
    /// The form was edited but not saved yet.
    Draft(Form),
    /// Answer to [`ToWindow::Show`]: the window is not in front of the user and
    /// closes now, to be opened again on the current desktop.
    Reopen,
}

pub fn write<T: Serialize>(writer: &mut impl Write, message: &T) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()
}

/// Reads the next message. Returns `None` when the other side is gone.
pub fn read<T: DeserializeOwned>(reader: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&line)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_pipe_in_order() {
        let status = Status {
            running: true,
            problem: Some("line one\nline two".into()),
        };
        let messages = [
            ToWindow::Init {
                form: Form {
                    settings: Settings::default(),
                    launch_at_login: true,
                },
                status: status.clone(),
            },
            ToWindow::Status(status),
            ToWindow::Theme(Theme::Light),
            ToWindow::Show,
            ToWindow::Saved(None),
        ];
        let mut pipe = Vec::new();
        for message in &messages {
            write(&mut pipe, message).unwrap();
        }
        let mut reader = pipe.as_slice();
        for message in messages {
            assert_eq!(read(&mut reader).unwrap(), Some(message));
        }
        assert_eq!(read::<ToWindow>(&mut reader).unwrap(), None);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(read::<ToWindow>(&mut b"hello\n".as_slice()).is_err());
    }

    #[test]
    fn window_names_round_trip() {
        for kind in [WindowKind::Settings, WindowKind::About] {
            assert_eq!(kind.to_string().parse(), Ok(kind));
        }
        assert!("other".parse::<WindowKind>().is_err());
    }
}
