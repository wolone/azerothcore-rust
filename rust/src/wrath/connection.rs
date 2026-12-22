//! Sequential post-authentication processing over bounded, typed channels.
//! The caller owns authentication, message validation, and the actual transport.

use super::{
    prepare_initial_world_view, CharacterWorldSnapshot, NpcCreateData, NpcInitialState,
    WorldEntryError, WorldRequest, WorldRequestRejected, WorldSession, WorldSessionError,
};
use crate::CreatureModel;
use sqlx::MySqlConnection;
use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc::{Receiver, Sender};
use wow_world_messages::{
    wrath::opcodes::{ClientOpcodeMessage, ServerOpcodeMessage},
    Guid,
};

/// A selected live NPC, supplied by the trusted map owner rather than the client.
pub struct RuntimeNpc {
    pub guid: Guid,
    pub model: CreatureModel,
    pub state: NpcInitialState,
}

struct ActiveMap {
    snapshot: CharacterWorldSnapshot,
    npcs: HashMap<u32, RuntimeNpc>,
}

impl ActiveMap {
    fn create_data(&self, id: u32) -> Option<NpcCreateData<'_>> {
        let npc = self.npcs.get(&id)?;
        let spawn = self.snapshot.spawns.iter().find(|spawn| spawn.guid == id)?;
        Some(NpcCreateData {
            spawn,
            guid: npc.guid,
            model: &npc.model,
            state: &npc.state,
        })
    }

    fn validate(&self) -> bool {
        let mut guids = HashSet::new();
        self.npcs.iter().all(|(&id, npc)| {
            !npc.guid.is_zero()
                && npc.guid != self.snapshot.character.mover
                && guids.insert(npc.guid)
                && self.snapshot.spawns.iter().any(|spawn| spawn.guid == id)
        })
    }
}

#[derive(Debug)]
pub enum WorldConnectionError {
    Rejected(WorldRequestRejected),
    Session(WorldSessionError),
    CharacterUnavailable,
    InvalidRuntimeMap,
    Entry(WorldEntryError),
    OutputClosed,
}

/// Runs exactly one previously authenticated session. Input contains only already-decoded,
/// externally validated messages; there is no socket listener or authentication shortcut.
/// Any handler failure terminates the session, rather than leaving partially delivered state.
pub async fn serve_world_session(
    mut session: WorldSession,
    characters_db: &mut MySqlConnection,
    world_db: &mut MySqlConnection,
    mut input: Receiver<ClientOpcodeMessage>,
    output: Sender<ServerOpcodeMessage>,
    radius: f32,
    mut initialize: impl FnMut(&CharacterWorldSnapshot) -> HashMap<u32, RuntimeNpc>,
) -> Result<(), WorldConnectionError> {
    let mut active: Option<ActiveMap> = None;
    while let Some(packet) = input.recv().await {
        let request = session
            .route(packet)
            .map_err(WorldConnectionError::Rejected)?;
        let packets: Vec<ServerOpcodeMessage> = match request {
            WorldRequest::CharacterList => {
                let roster = session
                    .roster(characters_db, world_db)
                    .await
                    .map_err(WorldConnectionError::Session)?;
                vec![roster.into()]
            }
            WorldRequest::CharacterSelection(request) => {
                let snapshot = session
                    .select(characters_db, world_db, &request)
                    .await
                    .map_err(WorldConnectionError::Session)?
                    .ok_or(WorldConnectionError::CharacterUnavailable)?;
                let npcs = initialize(&snapshot);
                let map = ActiveMap { snapshot, npcs };
                if !map.validate() {
                    return Err(WorldConnectionError::InvalidRuntimeMap);
                }
                let entry = prepare_initial_world_view(
                    map.snapshot.character.location,
                    map.snapshot.character.mover,
                    radius,
                    &map.snapshot.spawns,
                    |id| map.create_data(id),
                )
                .map_err(WorldConnectionError::Entry)?;
                let (location, nearby) = session
                    .enter_world(entry)
                    .map_err(WorldConnectionError::Session)?;
                active = Some(map);
                let mut packets = vec![location.into()];
                packets.extend(nearby.map(ServerOpcodeMessage::from));
                packets
            }
            WorldRequest::Movement(heartbeat) => {
                let map = active
                    .as_ref()
                    .ok_or(WorldConnectionError::InvalidRuntimeMap)?;
                session
                    .movement_update(
                        &heartbeat,
                        &map.snapshot.spawns,
                        |id| map.npcs.get(&id).map(|npc| npc.guid),
                        |id| map.create_data(id),
                    )
                    .map_err(WorldConnectionError::Session)?
                    .map(ServerOpcodeMessage::from)
                    .into_iter()
                    .collect()
            }
        };
        for packet in packets {
            output
                .send(packet)
                .await
                .map_err(|_| WorldConnectionError::OutputClosed)?;
        }
    }
    Ok(())
}
