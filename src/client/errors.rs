use std::io;

use crate::protocol;
use crate::server::socket_paths::client_socket_path;

/// Errors that can occur during client operation.
#[derive(Debug)]
pub enum ClientError {
    /// Could not connect to the server's client socket.
    ConnectionFailed(io::Error),
    /// Server rejected our handshake.
    HandshakeRejected { version: u32, error: String },
    /// Server shut down.
    ServerShutdown { reason: Option<String> },
    /// Lost connection to the server.
    ConnectionLost(io::Error),
    /// Protocol error (framing, deserialization).
    Protocol(protocol::FramingError),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::ConnectionFailed(err) => {
                write!(
                    f,
                    "{}",
                    connection_failed_message(err, &client_socket_path())
                )
            }
            ClientError::HandshakeRejected { version, error } => {
                write!(
                    f,
                    "{}",
                    crate::i18n::trf(
                        "server rejected handshake (version {0}): {1}",
                        &[&version.to_string(), error]
                    )
                )
            }
            ClientError::ServerShutdown { reason } => {
                match reason.as_deref() {
                    Some("detached") => {
                        if let Ok(reattach_command) =
                            std::env::var(crate::remote::REATTACH_COMMAND_ENV_VAR)
                        {
                            write!(f, "{}", crate::i18n::tr("detached from remote server"))?;
                            write!(
                                f,
                                "\n{}",
                                crate::i18n::trf("Run `{0}` to reattach", &[&reattach_command])
                            )?;
                        } else {
                            write!(f, "{}", crate::i18n::tr("detached from server"))?;
                            write!(
                                f,
                                "\n{}",
                                crate::i18n::trf(
                                    "Run `{0}` to reattach",
                                    &[&crate::session::local_attach_command()]
                                )
                            )?;
                        }
                    }
                    _ => {
                        write!(f, "{}", crate::i18n::tr("server shut down"))?;
                        if let Some(reason) = reason {
                            write!(f, ": {reason}")?;
                        }
                    }
                }
                Ok(())
            }
            ClientError::ConnectionLost(err) => {
                let reattach_command = std::env::var(crate::remote::REATTACH_COMMAND_ENV_VAR).ok();
                write!(
                    f,
                    "{}",
                    connection_lost_message(err, reattach_command.as_deref())
                )
            }
            ClientError::Protocol(err) => write!(f, "{}", protocol_error_message(err)),
        }
    }
}

/// The message of a failed connection to the local server.
fn connection_failed_message(err: &io::Error, socket_path: &std::path::Path) -> String {
    format!(
        "{}{err}{}{}{}",
        crate::i18n::tr("failed to connect to server: "),
        crate::i18n::tr("\nIs herdr server running? Start it with `herdr server`."),
        crate::i18n::tr("\nSocket path: "),
        socket_path.display()
    )
}

/// The message of a lost connection: to a remote server whose reattach
/// command is known, otherwise to the local server.
fn connection_lost_message(err: &io::Error, reattach_command: Option<&str>) -> String {
    match reattach_command {
        Some(reattach_command) => format!(
            "{}{err}\n{}\n{}",
            crate::i18n::tr("lost connection to remote Herdr: "),
            crate::i18n::tr("If the remote server survived the SSH or network drop, its panes may still be running."),
            crate::i18n::trf("Run `{0}` to reattach", &[reattach_command])
        ),
        None => format!("{}{err}", crate::i18n::tr("lost connection to server: ")),
    }
}

/// The message of a protocol error.
fn protocol_error_message(err: &protocol::FramingError) -> String {
    format!("{}{err}", crate::i18n::tr("protocol error: "))
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ClientError::ConnectionFailed(err) => Some(err),
            ClientError::ConnectionLost(err) => Some(err),
            ClientError::Protocol(err) => Some(err),
            _ => None,
        }
    }
}

impl From<protocol::FramingError> for ClientError {
    fn from(err: protocol::FramingError) -> Self {
        match err {
            protocol::FramingError::UnexpectedEof => ClientError::ConnectionLost(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                crate::i18n::tr("server closed connection"),
            )),
            protocol::FramingError::Io(err) => ClientError::ConnectionLost(err),
            err => ClientError::Protocol(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERR: &str = "boom";
    const SOCKET_PATH: &str = "/tmp/herdr/herdr.sock";
    const REATTACH_COMMAND: &str = "herdr --remote mac";

    fn error() -> io::Error {
        io::Error::other(ERR)
    }

    // The expected English text is the sentence of the upstream Herdr source:
    // "impl Display for ClientError" in src/client/errors.rs. The error texts
    // stand for what the operating system or the protocol layer reports.

    #[test]
    fn connection_failed_message_keeps_the_upstream_sentence() {
        crate::i18n::testing::assert_two_part_message(
            || connection_failed_message(&error(), std::path::Path::new(SOCKET_PATH)),
            &["failed to connect to server: ", "\nIs herdr server running? Start it with `herdr server`.", "\nSocket path: "],
            "failed to connect to server: boom\nIs herdr server running? Start it with `herdr server`.\nSocket path: /tmp/herdr/herdr.sock",
        );
    }

    #[test]
    fn remote_connection_lost_message_keeps_the_upstream_sentence() {
        crate::i18n::testing::assert_two_part_message(
            || connection_lost_message(&error(), Some(REATTACH_COMMAND)),
            &["lost connection to remote Herdr: ", "If the remote server survived the SSH or network drop, its panes may still be running.", "Run `{0}` to reattach"],
            "lost connection to remote Herdr: boom\nIf the remote server survived the SSH or network drop, its panes may still be running.\nRun `herdr --remote mac` to reattach",
        );
    }

    #[test]
    fn local_connection_lost_message_keeps_the_upstream_sentence() {
        crate::i18n::testing::assert_two_part_message(
            || connection_lost_message(&error(), None),
            &["lost connection to server: "],
            "lost connection to server: boom",
        );
    }

    #[test]
    fn protocol_error_message_keeps_the_upstream_sentence() {
        crate::i18n::testing::assert_two_part_message(
            || ClientError::Protocol(protocol::FramingError::UnexpectedEof).to_string(),
            &["protocol error: "],
            "protocol error: unexpected end of stream",
        );
    }

    /// "Display" writes what the message functions return and adds no text
    /// of its own.
    #[test]
    fn display_writes_the_messages_of_the_message_functions() {
        let reattach_command = std::env::var(crate::remote::REATTACH_COMMAND_ENV_VAR).ok();
        assert_eq!(
            ClientError::ConnectionLost(error()).to_string(),
            connection_lost_message(&error(), reattach_command.as_deref())
        );
    }
}
