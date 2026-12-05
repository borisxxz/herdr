use std::fmt;

use crate::api::schema::{ErrorBody, ErrorResponse};

#[derive(Debug)]
pub(super) struct ProtocolMismatchReported;

impl fmt::Display for ProtocolMismatchReported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("protocol mismatch was already reported")
    }
}

impl std::error::Error for ProtocolMismatchReported {}

pub(super) fn mismatch_response(
    request_id: &str,
    server_protocol: u32,
    restart_guidance: &str,
) -> Option<ErrorResponse> {
    let client_protocol = crate::protocol::PROTOCOL_VERSION;
    if client_protocol == server_protocol {
        return None;
    }

    let message = if client_protocol > server_protocol {
        format!(
            "{} {}",
            crate::i18n::trf(
                "client protocol {0} is newer than server protocol {1}; restart the Herdr server before using this command.",
                &[&client_protocol.to_string(), &server_protocol.to_string()],
            ),
            restart_guidance
        )
    } else {
        crate::i18n::trf(
            "client protocol {0} is older than server protocol {1}; upgrade the Herdr client before using this command",
                &[&client_protocol.to_string(), &server_protocol.to_string()],
        )
    };

    Some(ErrorResponse {
        id: request_id.to_string(),
        error: ErrorBody {
            code: "protocol_mismatch".into(),
            message,
        },
    })
}

pub(super) fn reported_error() -> std::io::Error {
    std::io::Error::other(ProtocolMismatchReported)
}

pub(super) fn was_reported(err: &std::io::Error) -> bool {
    err.get_ref()
        .and_then(|source| source.downcast_ref::<ProtocolMismatchReported>())
        .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_protocol_has_no_error() {
        assert!(mismatch_response("req", crate::protocol::PROTOCOL_VERSION, "restart").is_none());
    }

    #[test]
    fn older_server_error_preserves_request_id_and_guidance() {
        let response = mismatch_response(
            "cli:agent:wait",
            crate::protocol::PROTOCOL_VERSION - 1,
            "Run the session stop command, then restart.",
        )
        .unwrap();

        assert_eq!(response.id, "cli:agent:wait");
        assert_eq!(response.error.code, "protocol_mismatch");
        assert!(response.error.message.contains(&format!(
            "client protocol {}",
            crate::protocol::PROTOCOL_VERSION
        )));
        assert!(response.error.message.contains(&format!(
            "server protocol {}",
            crate::protocol::PROTOCOL_VERSION - 1
        )));
        assert!(response.error.message.contains("restart"));
    }

    #[test]
    fn newer_server_error_tells_user_to_upgrade_client() {
        let response = mismatch_response(
            "cli:pane:list",
            crate::protocol::PROTOCOL_VERSION + 1,
            "unused restart guidance",
        )
        .unwrap();

        assert!(response
            .error
            .message
            .contains("older than server protocol"));
        assert!(response.error.message.contains("upgrade the Herdr client"));
        assert!(!response.error.message.contains("unused restart guidance"));
    }

    #[test]
    fn reported_error_is_recognizable_without_string_matching() {
        assert!(was_reported(&reported_error()));
        assert!(!was_reported(&std::io::Error::other(
            "protocol mismatch was already reported"
        )));
    }

    // The expected English text is the message of the upstream Herdr source:
    // `mismatch_response` in src/cli/protocol_guard.rs.
    #[test]
    fn newer_client_message_keeps_the_upstream_sentence() {
        let client_protocol = crate::protocol::PROTOCOL_VERSION;
        let server_protocol = client_protocol - 1;
        let restart_guidance = "Run the session stop command, then restart.";
        crate::i18n::testing::assert_two_part_message(
            || mismatch_response("req", server_protocol, restart_guidance).unwrap().error.message,
            &["client protocol {0} is newer than server protocol {1}; restart the Herdr server before using this command."],
            &format!("client protocol {client_protocol} is newer than server protocol {server_protocol}; restart the Herdr server before using this command. {restart_guidance}"),
        );
    }

    #[test]
    fn older_client_message_keeps_the_upstream_sentence() {
        let client_protocol = crate::protocol::PROTOCOL_VERSION;
        let server_protocol = client_protocol + 1;
        crate::i18n::testing::assert_two_part_message(
            || mismatch_response("req", server_protocol, "unused restart guidance").unwrap().error.message,
            &["client protocol {0} is older than server protocol {1}; upgrade the Herdr client before using this command"],
            &format!("client protocol {client_protocol} is older than server protocol {server_protocol}; upgrade the Herdr client before using this command"),
        );
    }
}
