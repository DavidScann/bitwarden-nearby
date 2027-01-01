//! What is enrolled, which phone is connected and the single pending request.
use crate::protocol::{self as p, ToPhone};
use p256::ecdsa::SigningKey;
use serde::{Deserialize, Serialize};
use socket2::Socket;
use std::io::{self, Write};
use std::net::Shutdown;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// Polkit kills its helper after 10 seconds, so answer before that.
pub const WAIT: Duration = Duration::from_millis(8500);
/// A reachable phone confirms receipt well within this. Otherwise give up.
pub const SEEN: Duration = Duration::from_millis(2500);
pub const TTL: Duration = Duration::from_secs(30);
pub const PAIRING: Duration = Duration::from_secs(180);
const STRIKE_WINDOW: Duration = Duration::from_secs(120);
const MAX_STRIKES: usize = 4;

#[derive(Clone, Serialize, Deserialize)]
pub struct Phone {
    pub name: String,
    /// Linux account this phone may approve for.
    pub user: String,
    /// Identifies the phone when it connects. Usable without a fingerprint.
    pub link: String,
    /// Signs approvals. The phone releases it only after a fingerprint.
    pub approve: String,
}

/// Expires by whichever clock moves further. The monotonic clock stops during
/// suspend, the wall clock can be set back.
#[derive(Clone, Copy)]
struct Deadline(Instant, SystemTime);

impl Deadline {
    fn after(d: Duration) -> Self {
        Self(Instant::now() + d, SystemTime::now() + d)
    }
    fn passed(&self) -> bool {
        Instant::now() >= self.0 || SystemTime::now() >= self.1
    }
}

struct Pending {
    id: [u8; 32],
    user: String,
    deadline: Deadline,
    seen: bool,
    approved: bool,
    waiters: usize,
}

struct Link {
    generation: u64,
    stream: Socket,
    session: Vec<u8>,
}

struct Pairing {
    secret: [u8; 32],
    user: String,
    deadline: Deadline,
}

#[derive(Default)]
struct Inner {
    phone: Option<Phone>,
    link: Option<Link>,
    generation: u64,
    pending: Option<Pending>,
    pairing: Option<Pairing>,
    strikes: Vec<Instant>,
}

pub struct State {
    key: SigningKey,
    pub server: Vec<u8>,
    pub host: String,
    /// Set when phones connect over TCP, so pairing links include an address.
    pub wifi_port: Option<u16>,
    dir: PathBuf,
    inner: Mutex<Inner>,
    changed: Condvar,
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("new");
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(temporary, path)
}

fn send(stream: &Socket, message: &ToPhone) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    (&*stream).write_all(&line)
}

impl State {
    pub fn load(dir: &Path, host: String) -> io::Result<Self> {
        let key_path = dir.join("server.key");
        let key = match std::fs::read(&key_path) {
            Ok(bytes) => SigningKey::from_slice(&bytes)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "server.key is damaged"))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let key = SigningKey::random(&mut rand_core::OsRng);
                write_private(&key_path, &key.to_bytes())?;
                key
            }
            Err(e) => return Err(e),
        };
        let phone = match std::fs::read(dir.join("phone.json")) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self {
            server: p::public_bytes(key.verifying_key()),
            key,
            host,
            wifi_port: None,
            dir: dir.to_owned(),
            inner: Mutex::new(Inner {
                phone,
                ..Inner::default()
            }),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> String {
        let inner = self.lock();
        match &inner.phone {
            None => "no phone paired".into(),
            Some(phone) => format!(
                "{} paired for {}, {}",
                phone.name,
                phone.user,
                if inner.link.is_some() {
                    "connected"
                } else {
                    "not connected"
                }
            ),
        }
    }

    /// Ask the phone. `true` only for a fresh, signed approval of this request.
    pub fn ask(&self, user: &str) -> bool {
        let start = Instant::now();
        let mut inner = self.lock();
        if inner.phone.as_ref().is_none_or(|phone| phone.user != user) {
            return false;
        }
        if inner.pending.as_ref().is_some_and(|x| x.deadline.passed()) {
            inner.expire();
        }
        // Join a request that is still on the phone, so pressing unlock again
        // after the first wait ran out does not raise a second prompt.
        let id = match &inner.pending {
            Some(pending) if pending.user == user => pending.id,
            Some(_) => return false,
            None => match self.start_request(&mut inner, user) {
                Some(id) => id,
                None => return false,
            },
        };
        if let Some(pending) = &mut inner.pending {
            pending.waiters += 1;
        }
        loop {
            let Some(pending) = inner.pending.as_mut().filter(|x| x.id == id) else {
                return false;
            };
            if pending.deadline.passed() {
                inner.expire();
                return false;
            }
            if pending.approved {
                inner.pending = None;
                inner.strikes.clear();
                return true;
            }
            let limit = if pending.seen { WAIT } else { SEEN };
            let Some(left) = limit.checked_sub(start.elapsed()).filter(|d| !d.is_zero()) else {
                pending.waiters -= 1;
                if !pending.seen {
                    inner.expire();
                }
                return false;
            };
            inner = self
                .changed
                .wait_timeout(inner, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn start_request(&self, inner: &mut Inner, user: &str) -> Option<[u8; 32]> {
        inner.strikes.retain(|t| t.elapsed() < STRIKE_WINDOW);
        if inner.strikes.len() >= MAX_STRIKES {
            return None;
        }
        let id = p::random32();
        let ttl_ms = TTL.as_millis() as u64;
        let link = inner.link.as_ref()?;
        let message = p::request_message(&link.session, &id, &self.host, user, ttl_ms);
        let request = ToPhone::Request {
            id: p::hex(&id),
            host: self.host.clone(),
            user: user.into(),
            action: p::ACTION.into(),
            ttl_ms,
            sig: p::sign(&self.key, &message),
        };
        if send(&link.stream, &request).is_err() {
            inner.drop_link();
            return None;
        }
        // Counts against the limit until it is approved.
        inner.strikes.push(Instant::now());
        inner.pending = Some(Pending {
            id,
            user: user.into(),
            deadline: Deadline::after(TTL),
            seen: false,
            approved: false,
            waiters: 0,
        });
        Some(id)
    }

    pub fn seen(&self, id: &str) {
        let mut inner = self.lock();
        if let Some(pending) = inner.pending.as_mut().filter(|x| p::hex(&x.id) == id) {
            pending.seen = true;
            self.changed.notify_all();
        }
    }

    pub fn decide(&self, id: &str, approve: bool, sig: &str) {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let (Some(phone), Some(pending)) = (&inner.phone, inner.pending.as_mut()) else {
            return;
        };
        if p::hex(&pending.id) != id || pending.approved || pending.deadline.passed() {
            return;
        }
        let (key, message) = if approve {
            (
                &phone.approve,
                p::approve_message(&self.server, &pending.id, &self.host, &pending.user),
            )
        } else {
            (&phone.link, p::deny_message(&self.server, &pending.id))
        };
        if !p::unhex(key).is_some_and(|key| p::verify(&key, &message, sig)) {
            eprintln!("ignored a decision with an invalid signature");
            return;
        }
        if approve {
            pending.approved = true;
            pending.seen = true;
            let reason = if pending.waiters > 0 {
                "approved"
            } else {
                "retry"
            };
            inner.close(reason);
        } else {
            inner.pending = None;
        }
        self.changed.notify_all();
    }

    pub fn begin_pairing(&self, user: &str) -> [u8; 32] {
        let secret = p::random32();
        self.lock().pairing = Some(Pairing {
            secret,
            user: user.into(),
            deadline: Deadline::after(PAIRING),
        });
        secret
    }

    /// Wait until the pairing started with `secret` succeeds or times out.
    pub fn wait_paired(&self, secret: &[u8; 32]) -> bool {
        let mut inner = self.lock();
        loop {
            match &inner.pairing {
                None => return inner.phone.is_some(),
                Some(x) if x.secret != *secret => return false,
                Some(x) if x.deadline.passed() => {
                    inner.pairing = None;
                    return false;
                }
                Some(_) => {}
            }
            inner = self
                .changed
                .wait_timeout(inner, Duration::from_secs(1))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    pub fn pairing_open(&self) -> bool {
        self.lock()
            .pairing
            .as_ref()
            .is_some_and(|x| !x.deadline.passed())
    }

    pub fn pair(&self, nonce: &[u8], message: &crate::protocol::FromPhone) -> Option<ToPhone> {
        use hmac::Mac;
        let crate::protocol::FromPhone::Pair {
            name,
            link,
            approve,
            link_sig,
            approve_sig,
            mac,
        } = message
        else {
            return None;
        };
        let mut inner = self.lock();
        let pairing = inner.pairing.as_ref().filter(|x| !x.deadline.passed())?;
        let (link_key, approve_key) = (p::unhex(link)?, p::unhex(approve)?);
        let proof = p::pair_message(&self.server, nonce, &link_key, &approve_key, name);
        p::mac(&pairing.secret, &proof)
            .verify_slice(&p::unhex(mac)?)
            .ok()?;
        if link_key == approve_key
            || !p::verify(&link_key, &proof, link_sig)
            || !p::verify(&approve_key, &proof, approve_sig)
        {
            return None;
        }
        let phone = Phone {
            name: name.chars().filter(|c| !c.is_control()).take(60).collect(),
            user: pairing.user.clone(),
            link: p::hex(&link_key),
            approve: p::hex(&approve_key),
        };
        let reply = p::paired_message(&self.server, nonce, &link_key, &approve_key);
        let reply = ToPhone::Paired {
            sig: p::sign(&self.key, &reply),
            mac: p::hex(&p::mac(&pairing.secret, &reply).finalize().into_bytes()),
        };
        let saved = serde_json::to_vec_pretty(&phone).map_err(io::Error::from);
        if let Err(e) = saved.and_then(|bytes| write_private(&self.dir.join("phone.json"), &bytes))
        {
            eprintln!("could not save the phone: {e}");
            return None;
        }
        inner.drop_link();
        inner.phone = Some(phone);
        inner.pairing = None;
        inner.strikes.clear();
        self.changed.notify_all();
        Some(reply)
    }

    pub fn unpair(&self) -> io::Result<()> {
        let mut inner = self.lock();
        inner.drop_link();
        inner.phone = None;
        inner.pairing = None;
        self.changed.notify_all();
        match std::fs::remove_file(self.dir.join("phone.json")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Check a connecting phone and make it the one that receives requests.
    pub fn connect(
        &self,
        stream: &Socket,
        nonce: &[u8],
        link: &str,
        phone_nonce: &str,
        sig: &str,
    ) -> Option<u64> {
        let (link_key, phone_nonce) = (p::unhex(link)?, p::unhex(phone_nonce)?);
        let mut inner = self.lock();
        let phone = inner.phone.as_ref()?;
        if phone.link != p::hex(&link_key)
            || phone_nonce.len() != 32
            || !p::verify(
                &link_key,
                &p::auth_message(&self.server, nonce, &phone_nonce),
                sig,
            )
        {
            return None;
        }
        let ready = p::sign(&self.key, &p::ready_message(&link_key, nonce, &phone_nonce));
        let copy = stream.try_clone().ok()?;
        send(&copy, &ToPhone::Ready { sig: ready }).ok()?;
        inner.drop_link();
        inner.generation += 1;
        let generation = inner.generation;
        inner.link = Some(Link {
            generation,
            stream: copy,
            session: [nonce, &phone_nonce[..]].concat(),
        });
        Some(generation)
    }

    pub fn ping(&self, generation: u64) -> bool {
        let mut inner = self.lock();
        let alive = inner
            .link
            .as_ref()
            .filter(|x| x.generation == generation)
            .map(|x| send(&x.stream, &ToPhone::Ping));
        if let Some(Err(_)) = alive {
            inner.drop_link();
        }
        matches!(alive, Some(Ok(())))
    }

    pub fn disconnect(&self, generation: u64) {
        let mut inner = self.lock();
        if inner
            .link
            .as_ref()
            .is_some_and(|x| x.generation == generation)
        {
            inner.drop_link();
            self.changed.notify_all();
        }
    }
}

impl Inner {
    fn close(&mut self, reason: &str) {
        if let (Some(link), Some(pending)) = (&self.link, &self.pending) {
            let _ = send(
                &link.stream,
                &ToPhone::Closed {
                    id: p::hex(&pending.id),
                    reason: reason.into(),
                },
            );
        }
    }

    fn expire(&mut self) {
        self.close("expired");
        self.pending = None;
    }

    /// Losing the phone also drops whatever it was being asked or had approved.
    fn drop_link(&mut self) {
        self.pending = None;
        if let Some(link) = self.link.take() {
            let _ = link.stream.shutdown(Shutdown::Both);
        }
    }
}
