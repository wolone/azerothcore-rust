//! Limits which decoded requests can reach each stage of the offline Wrath world flow.

use wow_world_messages::wrath::{
    opcodes::ClientOpcodeMessage, CMSG_PLAYER_LOGIN, MSG_MOVE_HEARTBEAT,
};

/// A stage supplied by the trusted session owner, never by the packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldStage {
    AwaitingAuthentication,
    CharacterSelection,
    InWorld,
}

#[derive(Debug)]
pub enum WorldRequest {
    CharacterList,
    CharacterSelection(CMSG_PLAYER_LOGIN),
    Movement(Box<MSG_MOVE_HEARTBEAT>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum WorldRequestRejected {
    NotAuthenticated,
    WrongStage,
    UnsupportedOpcode,
}

/// Routes only the supported post-authentication requests. It does not authenticate a client,
/// handle network framing, or advance the session stage.
pub fn route_world_request(
    stage: WorldStage,
    packet: ClientOpcodeMessage,
) -> Result<WorldRequest, WorldRequestRejected> {
    if stage == WorldStage::AwaitingAuthentication {
        return Err(WorldRequestRejected::NotAuthenticated);
    }
    match (stage, packet) {
        (WorldStage::CharacterSelection, ClientOpcodeMessage::CMSG_CHAR_ENUM) => {
            Ok(WorldRequest::CharacterList)
        }
        (WorldStage::CharacterSelection, ClientOpcodeMessage::CMSG_PLAYER_LOGIN(request)) => {
            Ok(WorldRequest::CharacterSelection(request))
        }
        (WorldStage::InWorld, ClientOpcodeMessage::MSG_MOVE_HEARTBEAT(heartbeat)) => {
            Ok(WorldRequest::Movement(heartbeat))
        }
        (
            _,
            ClientOpcodeMessage::CMSG_CHAR_ENUM
            | ClientOpcodeMessage::CMSG_PLAYER_LOGIN(_)
            | ClientOpcodeMessage::MSG_MOVE_HEARTBEAT(_),
        ) => Err(WorldRequestRejected::WrongStage),
        _ => Err(WorldRequestRejected::UnsupportedOpcode),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wow_world_messages::Guid;

    #[test]
    fn only_handles_character_screen_requests_in_that_stage() {
        let list = ClientOpcodeMessage::CMSG_CHAR_ENUM;
        assert_eq!(
            route_world_request(WorldStage::AwaitingAuthentication, list).unwrap_err(),
            WorldRequestRejected::NotAuthenticated
        );
        assert!(matches!(
            route_world_request(
                WorldStage::CharacterSelection,
                ClientOpcodeMessage::CMSG_CHAR_ENUM
            ),
            Ok(WorldRequest::CharacterList)
        ));
        assert_eq!(
            route_world_request(WorldStage::InWorld, ClientOpcodeMessage::CMSG_CHAR_ENUM)
                .unwrap_err(),
            WorldRequestRejected::WrongStage
        );

        let login = CMSG_PLAYER_LOGIN {
            guid: Guid::new(42),
        };
        assert!(matches!(
            route_world_request(WorldStage::CharacterSelection, login.into()),
            Ok(WorldRequest::CharacterSelection(request)) if request.guid == Guid::new(42)
        ));
    }

    #[test]
    fn movement_is_rejected_before_world_entry() {
        let movement = MSG_MOVE_HEARTBEAT::default();
        assert_eq!(
            route_world_request(WorldStage::CharacterSelection, movement.clone().into())
                .unwrap_err(),
            WorldRequestRejected::WrongStage
        );
        assert!(matches!(
            route_world_request(WorldStage::InWorld, movement.into()),
            Ok(WorldRequest::Movement(_))
        ));
    }
}
