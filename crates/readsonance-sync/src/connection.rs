//! How two devices start to talk: who they are, and what the one that calls wants.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use readsonance_library::{BookId, DeviceId, Fingerprint, Library, MOST_AHEAD, Peer};
use rustls::pki_types::{CertificateDer, ServerName};
use serde::{Deserialize, Serialize};
use tokio::io::BufStream;
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsStream;

use crate::error::{Refusal, SyncError};
use crate::identity::{Identity, fingerprint_of};
use crate::network::Network;
use crate::pairing::{Code, Invitations, Proof, Side};
use crate::tls::{Trusted, acceptor, connector};
use crate::wire::{SMALL, receive, send};

/// The version of the messages. Both devices need the same one.
const PROTOCOL: u32 = 1;
/// How long two devices can take to know each other.
const OPENING: Duration = Duration::from_secs(10);
/// How long a call can take until a device answers it. One on the same network needs much less.
const CALL: Duration = Duration::from_secs(3);
/// The name that the encryption needs for the other side. Nothing depends on it.
const SERVER_NAME: &str = "device.invalid";

/// An encrypted connection with another device.
pub(crate) type Channel = BufStream<TlsStream<TcpStream>>;

/// This device, as the others see it.
#[derive(Clone)]
pub(crate) struct Local {
    /// Its data.
    pub library: Library,
    /// Its key.
    pub identity: Arc<Identity>,
    /// Its name for the person.
    pub name: String,
    /// The port where it listens.
    pub port: u16,
    /// The devices that it talks to.
    pub network: Network,
}

/// The first message of each side. It keeps this form in every version, so that two versions can
/// tell that they are different.
#[derive(Serialize, Deserialize)]
struct Greeting {
    protocol: u32,
}

/// Who a device says it is. The certificate proves it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Introduction {
    device: DeviceId,
    name: String,
    /// The time there, in milliseconds since 1970.
    now: u64,
    port: u16,
}

/// What a device wants from the one that it calls.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Purpose {
    /// Both trust each other from now on.
    Pair { proof: Proof },
    /// Both get the changes of the other.
    Exchange,
    /// The file of a book, without the bytes that are there already.
    Book { book: BookId, from: u64 },
    /// The music for its book.
    Play,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    who: Introduction,
    purpose: Purpose,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
enum Answer {
    Welcome {
        who: Introduction,
        /// The proof that the device knows the code, when both pair.
        proof: Option<Proof>,
    },
    Refused(Refusal),
}

/// A device that called.
pub(crate) enum Visit {
    /// It has the right code, so both trust each other now.
    Paired(DeviceId),
    /// It is a known device that wants something.
    Asks {
        peer: Peer,
        purpose: Purpose,
        channel: Box<Channel>,
    },
}

impl Local {
    fn introduction(&self) -> Introduction {
        Introduction {
            device: self.library.device().clone(),
            name: self.name.clone(),
            now: self.library.now(),
            port: self.port,
        }
    }

    /// Whether the times are close enough. If they are not, the changes of one device would win
    /// against later ones of the other.
    fn agrees_on_time(&self, other: &Introduction) -> bool {
        self.library.now().abs_diff(other.now) <= MOST_AHEAD
    }

    /// Lets a device in that called this one. Until the end of this function, it can only send two
    /// small messages.
    pub(crate) async fn receive_visit(
        &self,
        stream: TcpStream,
        invitations: &Invitations,
    ) -> Result<Visit, SyncError> {
        timeout(OPENING, self.open_door(stream, invitations))
            .await
            .map_err(|_| SyncError::Silence)?
    }

    async fn open_door(
        &self,
        stream: TcpStream,
        invitations: &Invitations,
    ) -> Result<Visit, SyncError> {
        stream.set_nodelay(true)?;
        let ip = stream.peer_addr()?.ip();
        let stream = acceptor(&self.identity)?.accept(stream).await?;
        let caller = fingerprint(stream.get_ref().1.peer_certificates())?;
        let mut channel = BufStream::new(TlsStream::from(stream));
        greet(&mut channel).await?;
        let request: Request = receive(&mut channel, SMALL).await?;
        let known = self
            .library
            .peers()
            .await?
            .into_iter()
            .find(|peer| peer.fingerprint == caller && peer.device == request.who.device);
        let address = SocketAddr::new(ip, request.who.port).to_string();
        let (refusal, error) = match (request.purpose, known) {
            (Purpose::Pair { proof }, _) => {
                let own = self.identity.fingerprint();
                if let Some(secret) = invitations.accept(&proof, &caller, own) {
                    if let Err(error) = self.trust(&request.who, &caller, &address).await {
                        send(&mut channel, &Answer::Refused(Refusal::Failed)).await?;
                        close(&mut channel).await;
                        return Err(error);
                    }
                    let answer = Answer::Welcome {
                        who: self.introduction(),
                        proof: Some(secret.proof(Side::Listens, &caller, own)),
                    };
                    send(&mut channel, &answer).await?;
                    close(&mut channel).await;
                    return Ok(Visit::Paired(request.who.device));
                }
                (Refusal::Code, SyncError::Refused(Refusal::Code))
            }
            (_, None) => (Refusal::Unpaired, SyncError::Refused(Refusal::Unpaired)),
            (_, Some(_)) if !self.agrees_on_time(&request.who) => {
                (Refusal::Time, SyncError::Refused(Refusal::Time))
            }
            (purpose, Some(peer)) => {
                let address = (request.who.port != 0).then_some(address);
                self.library
                    .found_peer(&peer.device, &request.who.name, address.as_deref())
                    .await?;
                let answer = Answer::Welcome {
                    who: self.introduction(),
                    proof: None,
                };
                send(&mut channel, &answer).await?;
                return Ok(Visit::Asks {
                    peer,
                    purpose,
                    channel: Box::new(channel),
                });
            }
        };
        send(&mut channel, &Answer::Refused(refusal)).await?;
        close(&mut channel).await;
        Err(error)
    }

    /// Calls a known device and says what this one wants. It returns the device that answered,
    /// because an address can belong to another one now.
    pub(crate) async fn call(
        &self,
        address: SocketAddr,
        peers: &[Peer],
        purpose: Purpose,
    ) -> Result<(Peer, Channel), SyncError> {
        let known = peers.iter().map(|peer| peer.fingerprint.clone()).collect();
        let open = async {
            let (mut channel, listener) = self.connect(address, Trusted::Only(known)).await?;
            let (who, _) = self.ask(&mut channel, purpose).await?;
            let peer = peers
                .iter()
                .find(|peer| peer.fingerprint == listener && peer.device == who.device)
                .ok_or(SyncError::Wrong("device"))?;
            if !self.agrees_on_time(&who) {
                return Err(SyncError::Refused(Refusal::Time));
            }
            self.library
                .found_peer(&peer.device, &who.name, Some(&address.to_string()))
                .await?;
            Ok((peer.clone(), channel))
        };
        timeout(OPENING, open)
            .await
            .map_err(|_| SyncError::Silence)?
    }

    /// Pairs with the device at an address, which shows the code to the person.
    pub(crate) async fn pair(
        &self,
        address: SocketAddr,
        code: &Code,
    ) -> Result<DeviceId, SyncError> {
        let trusted = match &code.fingerprint {
            Some(fingerprint) => Trusted::Only([fingerprint.clone()].into()),
            None => Trusted::Any,
        };
        let open = async {
            let (mut channel, listener) = self.connect(address, trusted).await?;
            let own = self.identity.fingerprint();
            let proof = code.secret.proof(Side::Calls, own, &listener);
            let (who, answer) = self.ask(&mut channel, Purpose::Pair { proof }).await?;
            let is_right = answer
                .is_some_and(|proof| code.secret.verifies(&proof, Side::Listens, own, &listener));
            if !is_right {
                return Err(SyncError::Wrong("proof"));
            }
            self.trust(&who, &listener, &address.to_string()).await?;
            Ok(who.device)
        };
        timeout(OPENING, open)
            .await
            .map_err(|_| SyncError::Silence)?
    }

    async fn trust(
        &self,
        who: &Introduction,
        fingerprint: &Fingerprint,
        address: &str,
    ) -> Result<(), SyncError> {
        if who.device == *self.library.device() {
            return Err(SyncError::Wrong("device"));
        }
        self.library
            .add_peer(&who.device, &who.name, fingerprint)
            .await?;
        self.library
            .found_peer(&who.device, &who.name, Some(address))
            .await?;
        Ok(())
    }

    async fn connect(
        &self,
        address: SocketAddr,
        trusted: Trusted,
    ) -> Result<(Channel, Fingerprint), SyncError> {
        if !self.network.allows(address.ip()) {
            return Err(SyncError::Address);
        }
        let stream = timeout(CALL, TcpStream::connect(address))
            .await
            .map_err(|_| SyncError::Silence)??;
        stream.set_nodelay(true)?;
        let name =
            ServerName::try_from(SERVER_NAME).map_err(|_| SyncError::Wrong("server name"))?;
        let stream = connector(&self.identity, trusted)?
            .connect(name, stream)
            .await?;
        let listener = fingerprint(stream.get_ref().1.peer_certificates())?;
        Ok((BufStream::new(TlsStream::from(stream)), listener))
    }

    async fn ask(
        &self,
        channel: &mut Channel,
        purpose: Purpose,
    ) -> Result<(Introduction, Option<Proof>), SyncError> {
        greet(channel).await?;
        let request = Request {
            who: self.introduction(),
            purpose,
        };
        send(channel, &request).await?;
        match receive(channel, SMALL).await? {
            Answer::Welcome { who, proof } => Ok((who, proof)),
            Answer::Refused(refusal) => Err(SyncError::Refused(refusal)),
        }
    }
}

/// Ends a connection after the last message arrived. An error here changes nothing, because
/// everything was said.
pub(crate) async fn close(channel: &mut (impl tokio::io::AsyncWrite + Unpin)) {
    use tokio::io::AsyncWriteExt;
    let _ = timeout(CALL, channel.shutdown()).await;
}

async fn greet(channel: &mut Channel) -> Result<(), SyncError> {
    let own = Greeting { protocol: PROTOCOL };
    send(channel, &own).await?;
    let other: Greeting = receive(channel, SMALL).await?;
    if other.protocol == PROTOCOL {
        Ok(())
    } else {
        Err(SyncError::Version)
    }
}

fn fingerprint(certificates: Option<&[CertificateDer<'_>]>) -> Result<Fingerprint, SyncError> {
    match certificates {
        Some([certificate]) => fingerprint_of(certificate),
        _ => Err(SyncError::Wrong("certificate")),
    }
}
