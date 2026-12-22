//! World-session handoff using the established Wrath authentication library.
//! No listener, credential database, or account authorization policy is implemented here.

use super::WorldSession;
use sqlx::MySqlConnection;
use std::{net::Ipv4Addr, num::NonZeroU32};
use wow_srp::{
    normalized_string::NormalizedString,
    wrath_header::{ProofSeed, ServerCrypto},
};
use wow_world_messages::wrath::CMSG_AUTH_SESSION;

/// Account information obtained from a trusted login service after it has applied account,
/// ban, realm access, and session-expiration policies. Never construct from client values.
/// Deliberately not Debug or Clone, to avoid accidental credential exposure.
pub struct TrustedWorldAccount {
    account: NonZeroU32,
    username: NormalizedString,
    session_key: [u8; 40],
}

impl TrustedWorldAccount {
    pub fn new(account: NonZeroU32, username: NormalizedString, session_key: [u8; 40]) -> Self {
        Self {
            account,
            username,
            session_key,
        }
    }
}

/// Per-connection proof challenge. Consumed by verification, never reused.
pub struct WorldAuthChallenge {
    seed: ProofSeed,
    realm: NonZeroU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldAuthRejected {
    WrongBuild,
    WrongRealm,
    WrongAccount,
    InvalidProof,
}

/// Database-backed handoff errors. Transport callers should map authorization and proof
/// rejections to a generic failure response and avoid logging credentials.
#[derive(Debug)]
pub enum AuthDatabaseError {
    Unavailable,
    Rejected(WorldAuthRejected),
    Database(sqlx::Error),
}

const AUTHORIZED_ACCOUNT: &str = "
    SELECT a.id, a.username, a.session_key
    FROM account AS a
    INNER JOIN realmlist AS r ON r.id = ?
    WHERE a.username = ?
      AND a.session_key IS NOT NULL
      AND a.online = 0
      AND a.last_ip = ?
      AND a.lock_country = '00'
      AND a.expansion = 2
      AND TIMESTAMPDIFF(SECOND, a.last_login, CURRENT_TIMESTAMP) BETWEEN 0 AND ?
      AND r.flag = 0
      AND r.gamebuild = 12340
      AND COALESCE((
          SELECT aa.gmlevel FROM account_access AS aa
          WHERE aa.id = a.id AND aa.RealmID IN (-1, r.id)
          ORDER BY aa.RealmID DESC LIMIT 1
      ), 0) >= r.allowedSecurityLevel
      AND NOT EXISTS (
          SELECT 1 FROM account_banned AS ab WHERE ab.id = a.id AND ab.active = 1
            AND (ab.unbandate = ab.bandate OR ab.unbandate > UNIX_TIMESTAMP())
      )
      AND NOT EXISTS (
          SELECT 1 FROM ip_banned AS ipb WHERE ipb.ip = a.last_ip
            AND (ipb.unbandate = ipb.bandate OR ipb.unbandate > UNIX_TIMESTAMP())
      )
";

/// Only successful proof verification at this boundary creates this type.
pub struct VerifiedWorldSession {
    session: WorldSession,
    crypto: ServerCrypto,
}

impl WorldAuthChallenge {
    pub fn new(realm: NonZeroU32) -> Self {
        Self {
            seed: ProofSeed::new(),
            realm,
        }
    }

    pub fn seed(&self) -> u32 {
        self.seed.seed()
    }

    /// Read-only stock login database integration for an isolated, open, Wrath-only realm.
    ///
    /// This conservative initial policy requires the actual IPv4 peer to match the login
    /// service's recorded address, a fresh session and an unlocked country policy. It denies
    /// already-online accounts, unavailable realms and restricted accounts rather than
    /// guessing at policies not yet implemented. The peer is supplied by the transport.
    pub async fn verify_from_database(
        self,
        auth_db: &mut MySqlConnection,
        peer: Ipv4Addr,
        max_session_age_seconds: NonZeroU32,
        request: &CMSG_AUTH_SESSION,
    ) -> Result<VerifiedWorldSession, AuthDatabaseError> {
        if request.client_build != 12340 || request.realm_id != self.realm.get() {
            return Err(AuthDatabaseError::Unavailable);
        }
        let name =
            NormalizedString::new(&request.username).map_err(|_| AuthDatabaseError::Unavailable)?;
        let row = sqlx::query_as::<_, (u32, String, Vec<u8>)>(AUTHORIZED_ACCOUNT)
            .bind(self.realm.get())
            .bind(name.to_string())
            .bind(peer.to_string())
            .bind(max_session_age_seconds.get())
            .fetch_optional(auth_db)
            .await
            .map_err(AuthDatabaseError::Database)?
            .ok_or(AuthDatabaseError::Unavailable)?;
        let account = NonZeroU32::new(row.0).ok_or(AuthDatabaseError::Unavailable)?;
        let username = NormalizedString::new(row.1).map_err(|_| AuthDatabaseError::Unavailable)?;
        let key = row
            .2
            .try_into()
            .map_err(|_| AuthDatabaseError::Unavailable)?;
        self.verify(TrustedWorldAccount::new(account, username, key), request)
            .map_err(AuthDatabaseError::Rejected)
    }

    /// Uses a previously authorized account record. The library performs proof verification
    /// and initializes the normal Wrath header transport; it must succeed before creating
    /// the session. The transport owner must also enforce a challenge and request timeout.
    pub fn verify(
        self,
        account: TrustedWorldAccount,
        request: &CMSG_AUTH_SESSION,
    ) -> Result<VerifiedWorldSession, WorldAuthRejected> {
        if request.client_build != 12340 {
            return Err(WorldAuthRejected::WrongBuild);
        }
        if request.realm_id != self.realm.get() {
            return Err(WorldAuthRejected::WrongRealm);
        }
        let claimed = NormalizedString::new(&request.username)
            .map_err(|_| WorldAuthRejected::WrongAccount)?;
        if claimed != account.username {
            return Err(WorldAuthRejected::WrongAccount);
        }
        let crypto = self
            .seed
            .into_server_header_crypto(
                &account.username,
                account.session_key,
                request.client_proof,
                request.client_seed,
            )
            .map_err(|_| WorldAuthRejected::InvalidProof)?;
        Ok(VerifiedWorldSession {
            session: WorldSession::for_authenticated_account(account.account),
            crypto,
        })
    }
}

impl VerifiedWorldSession {
    /// Move the verified game session and its corresponding header transport to the owner.
    pub fn into_parts(self) -> (WorldSession, ServerCrypto) {
        (self.session, self.crypto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wrath::WorldRequest;
    use wow_world_messages::wrath::opcodes::ClientOpcodeMessage;

    const FIXTURE_KEY: [u8; 40] = [42; 40];

    fn trusted() -> TrustedWorldAccount {
        TrustedWorldAccount::new(
            NonZeroU32::new(10).unwrap(),
            NormalizedString::new("FIXTURE").unwrap(),
            FIXTURE_KEY,
        )
    }

    fn request(challenge: &WorldAuthChallenge) -> CMSG_AUTH_SESSION {
        let client = ProofSeed::new();
        let client_seed = client.seed();
        let (client_proof, _) = client.into_client_header_crypto(
            &NormalizedString::new("FIXTURE").unwrap(),
            FIXTURE_KEY,
            challenge.seed(),
        );
        CMSG_AUTH_SESSION {
            username: "FIXTURE".into(),
            client_build: 12340,
            realm_id: 1,
            client_seed,
            client_proof,
            ..Default::default()
        }
    }

    #[test]
    fn successful_proof_creates_a_character_screen_session() {
        let challenge = WorldAuthChallenge::new(NonZeroU32::new(1).unwrap());
        let request = request(&challenge);
        let verified = challenge.verify(trusted(), &request).unwrap();
        let (session, _) = verified.into_parts();
        assert!(matches!(
            session.route(ClientOpcodeMessage::CMSG_CHAR_ENUM),
            Ok(WorldRequest::CharacterList)
        ));
    }

    #[test]
    fn rejects_wrong_account_realm_build_and_proof() {
        let realm = NonZeroU32::new(1).unwrap();
        for expected in [
            WorldAuthRejected::WrongAccount,
            WorldAuthRejected::WrongRealm,
            WorldAuthRejected::WrongBuild,
            WorldAuthRejected::InvalidProof,
        ] {
            let challenge = WorldAuthChallenge::new(realm);
            let mut request = request(&challenge);
            match expected {
                WorldAuthRejected::WrongAccount => request.username = "OTHER".into(),
                WorldAuthRejected::WrongRealm => request.realm_id = 2,
                WorldAuthRejected::WrongBuild => request.client_build = 1,
                WorldAuthRejected::InvalidProof => request.client_proof = [0; 20],
            }
            assert!(
                matches!(challenge.verify(trusted(), &request), Err(error) if error == expected)
            );
        }
    }
}
