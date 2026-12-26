//! Joining a hub by an invite's link (ADR-0109): what the link says, what it invites to, and taking it with a secret that
//! is made here, of which the hub is told the hash alone.

use std::time::Duration;

use saarthi_client::Token;
use saarthi_client::v2::hub_client::HubClient;
use saarthi_client::v2::{InvitedRequest, RedeemRequest, RedeemResponse, invited_response::Kind};
use sha2::{Digest, Sha256};
use tokio::time::Instant;
use tonic::Code;
use tonic::transport::Channel;

use crate::hub::channel_to;
use crate::tailnet::TailnetLogin;

/// How long a code is asked again with when its answer does not come.
const ASKS_FOR: Duration = Duration::from_secs(30);

/// Why nobody joined. The words are for a person.
#[derive(Debug, Clone, PartialEq, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum JoinError {
    #[error("{reason}")]
    NoLink { reason: String },
    /// The invite was used, or is over, or never was: the hub says no more than that.
    #[error("{reason}")]
    Over { reason: String },
    /// Too many codes that are not good came from here.
    #[error("{reason}")]
    TooMany { reason: String },
    /// The hub is not reached. Nothing was spent.
    #[error("{reason}")]
    Away { reason: String },
    /// It was asked to let this in and nobody said what came of it. The same again, with the same secret, says.
    #[error("the hub did not answer. Join again with the same link: it goes on where this was")]
    NoAnswer { reason: String },
    /// Something else, such as a name that is held.
    #[error("{reason}")]
    Refused { reason: String },
}

/// Whom an invite's link is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum JoinKind {
    /// A phone, a laptop, a program of a person's.
    Device,
    Machine,
    App,
}

/// What an invite's link says. Its code and its key are for nobody else, and in no message.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct JoinLink {
    pub hub: String,
    pub code: String,
    pub kind: JoinKind,
    pub tailnet_key: Option<String>,
}

impl std::fmt::Debug for JoinLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a link to {}, for a {:?}", self.hub, self.kind)
    }
}

/// Reads an invite's link, `saarthi://join?v=2&…`.
#[uniffi::export]
pub fn join_link(text: &str) -> Result<JoinLink, JoinError> {
    let no = |why: &str| JoinError::NoLink { reason: why.into() };
    let query =
        text.trim().strip_prefix("saarthi://join?").ok_or_else(|| no("that is no invite's link: saarthi://join?…"))?;
    let (mut hub, mut code, mut kind, mut tailnet_key) = (String::new(), String::new(), JoinKind::Device, None);
    for (key, value) in query.split('&').filter_map(|p| p.split_once('=')) {
        let value = decoded(value).ok_or_else(|| no("the link is not whole"))?;
        match key {
            "v" if value != "2" => return Err(no("this link is for a newer saarthi: upgrade the one here")),
            "hub" => hub = value,
            "code" => code = value,
            "kind" if value == "machine" => kind = JoinKind::Machine,
            "kind" if value == "app" => kind = JoinKind::App,
            "tailnet_key" => tailnet_key = Some(value).filter(|k| !k.is_empty()),
            _ => {}
        }
    }
    if hub.is_empty() || code.is_empty() {
        return Err(no("the link is not whole"));
    }
    Ok(JoinLink { hub, code, kind, tailnet_key })
}

fn decoded(text: &str) -> Option<String> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let mut digit = || (bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

/// The SHA-256 of a secret or a code, as the hub keeps it.
#[uniffi::export]
pub fn secret_hash(secret: &str) -> String {
    Sha256::digest(secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A new secret for a device: 32 random bytes behind its kind.
#[uniffi::export]
pub fn device_secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random source");
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("sc_{hex}")
}

/// A name as one at a hub can be, of what somebody calls a thing: `pixel-9-pro` of `Pixel 9 Pro`.
#[uniffi::export]
pub fn hub_name(text: &str) -> String {
    let plain =
        text.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    plain.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

/// What an invite is, as whoever is invited is asked.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InviteInfo {
    /// How the hub calls itself.
    pub hub: String,
    /// As whom one joins.
    pub person: String,
    /// What the device will be called; empty when that is for it to say.
    pub name: String,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct JoinedHub {
    pub name: String,
    pub person: String,
}

/// What a device's invite is, without spending it. Through `tailnet` when that is given.
#[uniffi::export(async_runtime = "tokio")]
pub async fn look_at_invite(link: JoinLink, tailnet: Option<TailnetLogin>) -> Result<InviteInfo, JoinError> {
    let mut hub = HubClient::new(reached(&link, tailnet).await?);
    let asked = hub.invited(InvitedRequest { code: link.code }).await.map_err(why)?.into_inner();
    if asked.kind() != Kind::Client {
        return Err(JoinError::Refused { reason: "this invite is not for a device".into() });
    }
    Ok(InviteInfo { hub: asked.hub, person: asked.person, name: asked.name, expires_ms: asked.expires_ms })
}

/// Joins as a device with a secret of its own. Asked for again with the same one, after an answer that was lost, it comes out
/// the same.
#[uniffi::export(async_runtime = "tokio")]
pub async fn join_hub(
    link: JoinLink,
    tailnet: Option<TailnetLogin>,
    name: String,
    secret: String,
) -> Result<JoinedHub, JoinError> {
    let channel = reached(&link, tailnet).await?;
    let r = RedeemRequest { code: link.code, name, client_hash: secret_hash(&secret), ..Default::default() };
    let joined = redeem(&channel, r, &secret).await?;
    Ok(JoinedHub { name: joined.name, person: joined.person })
}

async fn reached(link: &JoinLink, tailnet: Option<TailnetLogin>) -> Result<Channel, JoinError> {
    channel_to(&link.hub, tailnet).await.map_err(|e| JoinError::Away { reason: e.to_string() })
}

/// Takes an invite. The answer may be lost: the same again is answered as the first was, and once the invite is over the
/// `secret` itself says whether it was taken.
pub async fn redeem(channel: &Channel, r: RedeemRequest, secret: &str) -> Result<RedeemResponse, JoinError> {
    let mut hub = HubClient::new(channel.clone());
    let until = Instant::now() + ASKS_FOR;
    loop {
        let answer = tokio::time::timeout(Duration::from_secs(10), hub.redeem(r.clone())).await;
        let lost = match answer {
            Ok(Ok(joined)) => return Ok(joined.into_inner()),
            Ok(Err(e)) if matches!(e.code(), Code::Unavailable | Code::Unknown | Code::Cancelled) => e.to_string(),
            Ok(Err(e)) => {
                // Over in the meantime, and taken before that?
                let you = saarthi_client::Hub::over(channel.clone(), Token::Text(secret.into())).hello().await;
                return match (e.code(), you.ok().and_then(|h| h.you)) {
                    (Code::NotFound, Some(you)) => {
                        let name = you.launcher.trim_start_matches("client:").to_string();
                        Ok(RedeemResponse { name, person: you.person, ..Default::default() })
                    }
                    _ => Err(why(e)),
                };
            }
            Err(_) => "no answer".into(),
        };
        if Instant::now() > until {
            return Err(JoinError::NoAnswer { reason: lost });
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Why the hub does not take a code.
pub fn why(e: tonic::Status) -> JoinError {
    let reason = e.message().to_string();
    match e.code() {
        Code::NotFound => JoinError::Over { reason },
        Code::ResourceExhausted => JoinError::TooMany { reason },
        Code::Unavailable | Code::Unknown | Code::Cancelled => JoinError::Away { reason },
        Code::Unimplemented => {
            JoinError::Refused { reason: "this hub knows no invites: it is of 0.30 or before".into() }
        }
        _ => JoinError::Refused { reason },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_says_where_and_by_which_code() {
        let link =
            join_link(" saarthi://join?v=2&hub=http%3A%2F%2Fhub%3A7700&kind=client&code=si_a-b&new=1\n").unwrap();
        assert_eq!((link.hub.as_str(), link.code.as_str(), &link.tailnet_key), ("http://hub:7700", "si_a-b", &None));
        let kind = |kind: &str| join_link(&format!("saarthi://join?v=2&hub=h&code=c&kind={kind}")).unwrap().kind;
        assert_eq!(
            [kind("client"), kind("machine"), kind("app")],
            [JoinKind::Device, JoinKind::Machine, JoinKind::App]
        );
        let with = join_link("saarthi://join?v=2&hub=h&code=si_secret&tailnet_key=tskey-a%2Fb").unwrap();
        assert_eq!(with.tailnet_key.as_deref(), Some("tskey-a/b"));
        let said = format!("{with:?}");
        assert!(!said.contains("tskey") && !said.contains("si_secret"), "{said}");
        for (bad, says) in [
            ("https://hub/enrol#se_x", "no invite's link"),
            ("saarthi://pair?v=1&address=a&token=t", "no invite's link"),
            ("saarthi://join?v=3&hub=h&code=c", "newer saarthi"),
            ("saarthi://join?v=2&hub=h", "not whole"),
            ("saarthi://join?v=2&hub=%zz&code=c", "not whole"),
        ] {
            let why = join_link(bad).unwrap_err().to_string();
            assert!(why.contains(says), "{bad}: {why}");
        }
    }

    #[test]
    fn a_device_has_a_name_that_a_hub_takes_and_a_secret_of_its_own() {
        assert_eq!(hub_name("Pixel 9 Pro (work)"), "pixel-9-pro-work");
        assert_eq!(hub_name("--"), "");
        let one = device_secret();
        assert!(one.starts_with("sc_") && one.len() == 67 && one != device_secret());
        assert_eq!(secret_hash("a").len(), 64);
    }
}
