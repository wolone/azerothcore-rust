//! In-memory world session state after an external authentication check.

use super::{
    load_character_list_preview, load_character_world_snapshot, route_world_request,
    BoundMovementView, CharacterListLoadError, CharacterWorldError, CharacterWorldSnapshot,
    InitialWorldView, MovementUpdateError, NpcCreateData, WorldRequest, WorldRequestRejected,
    WorldStage,
};
use crate::Spawn;
use sqlx::MySqlConnection;
use std::num::NonZeroU32;
use wow_world_messages::{
    wrath::{
        opcodes::ClientOpcodeMessage, CMSG_PLAYER_LOGIN, MSG_MOVE_HEARTBEAT, SMSG_CHAR_ENUM,
        SMSG_LOGIN_VERIFY_WORLD, SMSG_UPDATE_OBJECT,
    },
    Guid,
};

enum State {
    CharacterScreen,
    Loading { mover: Guid, map: u16 },
    InWorld(BoundMovementView),
}

/// The caller must supply the account ID of a successfully authenticated session.
pub struct WorldSession {
    account: NonZeroU32,
    state: State,
}

#[derive(Debug)]
pub enum WorldSessionError {
    WrongStage,
    InitialViewMismatch,
    Roster(CharacterListLoadError),
    Selection(CharacterWorldError),
    Movement(MovementUpdateError),
}

impl WorldSession {
    pub fn for_authenticated_account(account: NonZeroU32) -> Self {
        Self {
            account,
            state: State::CharacterScreen,
        }
    }

    pub fn route(&self, packet: ClientOpcodeMessage) -> Result<WorldRequest, WorldRequestRejected> {
        let stage = match self.state {
            State::CharacterScreen => WorldStage::CharacterSelection,
            State::Loading { .. } => return Err(WorldRequestRejected::WrongStage),
            State::InWorld(_) => WorldStage::InWorld,
        };
        route_world_request(stage, packet)
    }

    pub async fn roster(
        &self,
        characters_db: &mut MySqlConnection,
        world_db: &mut MySqlConnection,
    ) -> Result<SMSG_CHAR_ENUM, WorldSessionError> {
        if !matches!(self.state, State::CharacterScreen) {
            return Err(WorldSessionError::WrongStage);
        }
        load_character_list_preview(characters_db, world_db, self.account.get())
            .await
            .map_err(WorldSessionError::Roster)
    }

    pub async fn select(
        &mut self,
        characters_db: &mut MySqlConnection,
        world_db: &mut MySqlConnection,
        request: &CMSG_PLAYER_LOGIN,
    ) -> Result<Option<CharacterWorldSnapshot>, WorldSessionError> {
        if !matches!(self.state, State::CharacterScreen) {
            return Err(WorldSessionError::WrongStage);
        }
        let selected =
            load_character_world_snapshot(characters_db, world_db, self.account.get(), request)
                .await
                .map_err(WorldSessionError::Selection)?;
        if let Some(snapshot) = &selected {
            self.state = State::Loading {
                mover: snapshot.character.mover,
                map: snapshot.character.location.map,
            };
        }
        Ok(selected)
    }

    /// Commits the transition only after the caller prepares the selected mover and map.
    pub fn enter_world(
        &mut self,
        initial: InitialWorldView,
    ) -> Result<(SMSG_LOGIN_VERIFY_WORLD, Option<SMSG_UPDATE_OBJECT>), WorldSessionError> {
        let State::Loading { mover, map } = self.state else {
            return Err(WorldSessionError::WrongStage);
        };
        if initial.movement.mover != mover
            || initial.location.map.as_int() != u32::from(map)
            || initial.movement.tracker.map() != map
        {
            return Err(WorldSessionError::InitialViewMismatch);
        }
        self.state = State::InWorld(initial.movement);
        Ok((initial.location, initial.nearby))
    }

    pub fn movement_update<'a>(
        &mut self,
        heartbeat: &MSG_MOVE_HEARTBEAT,
        spawns: &[Spawn],
        resolve_left: impl FnMut(u32) -> Option<Guid>,
        resolve_entered: impl FnMut(u32) -> Option<NpcCreateData<'a>>,
    ) -> Result<Option<SMSG_UPDATE_OBJECT>, WorldSessionError> {
        let State::InWorld(view) = &mut self.state else {
            return Err(WorldSessionError::WrongStage);
        };
        view.build_heartbeat_update(heartbeat, spawns, resolve_left, resolve_entered)
            .map_err(WorldSessionError::Movement)
    }
}
