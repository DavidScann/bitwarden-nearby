//! Drives the real sockets with a software phone.
use nearbyd::protocol::{self as p, FromPhone, ToPhone};
use nearbyd::server::{Access, serve_local, serve_phone, serve_tcp};
use nearbyd::state::State;
use p256::ecdsa::SigningKey;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct Pc {
    state: Arc<State>,
    socket: PathBuf,
    dir: PathBuf,
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").unwrap().uid()
}

fn pc_with(access: Access) -> Pc {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "nearbyd-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let state = Arc::new(State::load(&dir, "test-pc".into()).unwrap());
    let socket = dir.join("s");
    let local = UnixListener::bind(&socket).unwrap();
    let copy = state.clone();
    std::thread::spawn(move || serve_local(local, copy, access));
    Pc { state, socket, dir }
}

fn pc() -> Pc {
    pc_with(Access {
        ask: my_uid(),
        manage: u32::MAX,
    })
}

struct Phone {
    link: SigningKey,
    approve: SigningKey,
}

struct Line {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
}

struct Request {
    id: Vec<u8>,
    host: String,
    user: String,
}

impl Line {
    fn open(pc: &Pc) -> (Self, Vec<u8>, Vec<u8>) {
        let (stream, server) = UnixStream::pair().unwrap();
        let state = pc.state.clone();
        std::thread::spawn(move || {
            let _ = serve_phone(&server.into(), &state);
        });
        stream
            .set_read_timeout(Some(Duration::from_secs(12)))
            .unwrap();
        let mut line = Self {
            reader: BufReader::new(stream.try_clone().unwrap()),
            stream,
        };
        let Some(ToPhone::Hello {
            v: 1,
            server,
            nonce,
        }) = line.receive()
        else {
            panic!("no hello")
        };
        (line, p::unhex(&server).unwrap(), p::unhex(&nonce).unwrap())
    }
    fn send(&mut self, message: &FromPhone) {
        let _ = writeln!(self.stream, "{}", serde_json::to_string(message).unwrap());
    }
    fn receive(&mut self) -> Option<ToPhone> {
        let mut text = String::new();
        self.reader.read_line(&mut text).ok().filter(|n| *n > 0)?;
        Some(serde_json::from_str(&text).unwrap())
    }
    fn request(&mut self) -> Request {
        let Some(ToPhone::Request {
            id,
            host,
            user,
            action,
            ..
        }) = self.receive()
        else {
            panic!("no request")
        };
        assert_eq!(action, p::ACTION);
        self.send(&FromPhone::Seen { id: id.clone() });
        Request {
            id: p::unhex(&id).unwrap(),
            host,
            user,
        }
    }
    fn approve(&mut self, pc: &Pc, r: &Request, key: &SigningKey) {
        let sig = p::sign(
            key,
            &p::approve_message(&pc.state.server, &r.id, &r.host, &r.user),
        );
        self.send(&FromPhone::Decision {
            id: p::hex(&r.id),
            approve: true,
            sig,
        });
    }
    fn closed(&mut self) -> String {
        match self.receive() {
            Some(ToPhone::Closed { reason, .. }) => reason,
            other => panic!("expected closed, got {other:?}"),
        }
    }
}

impl Phone {
    fn new() -> Self {
        let key = || SigningKey::random(&mut rand_core::OsRng);
        Self {
            link: key(),
            approve: key(),
        }
    }
    fn try_pair(&self, pc: &Pc, secret: &[u8]) -> bool {
        let (mut line, server, nonce) = Line::open(pc);
        let (link, approve) = (
            p::public_bytes(self.link.verifying_key()),
            p::public_bytes(self.approve.verifying_key()),
        );
        let proof = p::pair_message(&server, &nonce, &link, &approve, "Test phone");
        use hmac::Mac;
        line.send(&FromPhone::Pair {
            name: "Test phone".into(),
            link: p::hex(&link),
            approve: p::hex(&approve),
            link_sig: p::sign(&self.link, &proof),
            approve_sig: p::sign(&self.approve, &proof),
            mac: p::hex(&p::mac(secret, &proof).finalize().into_bytes()),
        });
        let Some(ToPhone::Paired { sig, mac }) = line.receive() else {
            return false;
        };
        let expected = p::paired_message(&server, &nonce, &link, &approve);
        assert!(p::verify(&server, &expected, &sig));
        p::mac(secret, &expected)
            .verify_slice(&p::unhex(&mac).unwrap())
            .unwrap();
        true
    }
    fn paired(pc: &Pc) -> Self {
        let phone = Self::new();
        assert!(phone.try_pair(pc, &pc.state.begin_pairing("alex")));
        phone
    }
    fn connect(&self, pc: &Pc) -> Option<Line> {
        let (mut line, server, nonce) = Line::open(pc);
        let (link, mine) = (p::public_bytes(self.link.verifying_key()), p::random32());
        let sig = p::sign(&self.link, &p::auth_message(&server, &nonce, &mine));
        line.send(&FromPhone::Auth {
            link: p::hex(&link),
            nonce: p::hex(&mine),
            sig,
        });
        let Some(ToPhone::Ready { sig }) = line.receive() else {
            return None;
        };
        assert!(p::verify(
            &server,
            &p::ready_message(&link, &nonce, &mine),
            &sig
        ));
        Some(line)
    }
}

fn ask_as(pc: &Pc, line: &str) -> JoinHandle<(String, Duration)> {
    let (socket, line) = (pc.socket.clone(), line.to_owned());
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut stream = UnixStream::connect(socket).unwrap();
        // A refused caller may be hung up on before the line is written.
        let _ = writeln!(stream, "{line}");
        let mut reply = String::new();
        let _ = BufReader::new(stream).read_line(&mut reply);
        (reply.trim().into(), start.elapsed())
    })
}

fn ask(pc: &Pc) -> JoinHandle<(String, Duration)> {
    ask_as(pc, "ask alex")
}

#[test]
fn a_signed_approval_says_yes_once() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let mut line = phone.connect(&pc).unwrap();
    let asked = ask(&pc);
    let request = line.request();
    assert_eq!(
        (request.host.as_str(), request.user.as_str()),
        ("test-pc", "alex")
    );
    line.approve(&pc, &request, &phone.approve);
    assert_eq!(asked.join().unwrap().0, "yes");
    assert_eq!(line.closed(), "approved");
    // Replaying it does nothing for the next request.
    let asked = ask(&pc);
    let next = line.request();
    assert_ne!(next.id, request.id);
    line.approve(&pc, &request, &phone.approve);
    let sig = p::sign(&phone.link, &p::deny_message(&pc.state.server, &next.id));
    line.send(&FromPhone::Decision {
        id: p::hex(&next.id),
        approve: false,
        sig,
    });
    assert_eq!(asked.join().unwrap().0, "no");
}

#[test]
fn system_unlock_is_denied_immediately_without_a_phone() {
    let pc = pc();
    for _ in 0..2 {
        let (answer, took) = ask(&pc).join().unwrap();
        assert_eq!(answer, "no");
        assert!(took < Duration::from_secs(2));
        Phone::paired(&pc); // paired but not connected the second time
    }
}

#[test]
fn reconnect_discards_the_previous_bluetooth_request() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let mut first = phone.connect(&pc).unwrap();
    let abandoned = ask(&pc);
    let previous = first.request();
    drop(first);
    assert_eq!(abandoned.join().unwrap().0, "no");

    let mut second = phone.connect(&pc).unwrap();
    let retry = ask(&pc);
    let fresh = second.request();
    assert_ne!(previous.id, fresh.id);
    second.approve(&pc, &previous, &phone.approve);
    let sig = p::sign(&phone.link, &p::deny_message(&pc.state.server, &fresh.id));
    second.send(&FromPhone::Decision {
        id: p::hex(&fresh.id),
        approve: false,
        sig,
    });
    assert_eq!(retry.join().unwrap().0, "no");
    let next = ask(&pc);
    let request = second.request();
    second.approve(&pc, &request, &phone.approve);
    assert_eq!(next.join().unwrap().0, "yes");
}

#[test]
fn a_silent_phone_is_denied_quickly() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let mut line = phone.connect(&pc).unwrap();
    let asked = ask(&pc);
    assert!(matches!(line.receive(), Some(ToPhone::Request { .. })));
    let (answer, took) = asked.join().unwrap();
    assert_eq!(answer, "no");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(line.closed(), "expired");
}

#[test]
fn a_late_approval_counts_for_the_next_press_only() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let mut line = phone.connect(&pc).unwrap();
    let asked = ask(&pc);
    let request = line.request();
    let (answer, took) = asked.join().unwrap();
    assert_eq!(answer, "no");
    assert!(
        took < Duration::from_millis(9500),
        "Polkit would have killed the helper: {took:?}"
    );
    line.approve(&pc, &request, &phone.approve);
    assert_eq!(line.closed(), "retry");
    assert_eq!(ask(&pc).join().unwrap().0, "yes");
    let asked = ask(&pc);
    assert_ne!(line.request().id, request.id);
    drop(line);
    assert_eq!(asked.join().unwrap().0, "no");
}

#[test]
fn wrong_keys_and_altered_details_are_refused() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let mut line = phone.connect(&pc).unwrap();
    let asked = ask(&pc);
    let request = line.request();
    // The key that needs no fingerprint must not be able to approve.
    line.approve(&pc, &request, &phone.link);
    line.approve(&pc, &request, &Phone::new().approve);
    let other = Request {
        host: "other-pc".into(),
        id: request.id.clone(),
        user: request.user.clone(),
    };
    line.approve(&pc, &other, &phone.approve);
    assert_eq!(asked.join().unwrap().0, "no");
    drop(line);
    assert!(
        Phone::new().connect(&pc).is_none(),
        "an unknown phone connected"
    );
}

#[test]
fn pairing_needs_the_secret_and_works_once() {
    let pc = pc();
    assert!(
        !Phone::new().try_pair(&pc, &[0; 32]),
        "paired while pairing was closed"
    );
    let secret = pc.state.begin_pairing("alex");
    assert!(!Phone::new().try_pair(&pc, &[0; 32]));
    let phone = Phone::new();
    assert!(phone.try_pair(&pc, &secret));
    assert!(!Phone::new().try_pair(&pc, &secret));
    let _line = phone.connect(&pc).unwrap();
    assert_eq!(pc.state.status(), "Test phone paired for alex, connected");
}

#[test]
fn pairing_survives_a_restart_and_ends_with_unpair() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let again = State::load(&pc.dir, "test-pc".into()).unwrap();
    assert_eq!(again.server, pc.state.server);
    assert_eq!(again.status(), "Test phone paired for alex, not connected");
    pc.state.unpair().unwrap();
    assert!(phone.connect(&pc).is_none());
    assert_eq!(
        State::load(&pc.dir, "x".into()).unwrap().status(),
        "no phone paired"
    );
}

#[test]
fn other_accounts_and_repeated_requests_do_not_reach_the_phone() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let mut line = phone.connect(&pc).unwrap();
    assert_eq!(ask_as(&pc, "ask root").join().unwrap().0, "no");
    for _ in 0..4 {
        let asked = ask(&pc);
        let r = line.request();
        let sig = p::sign(&phone.link, &p::deny_message(&pc.state.server, &r.id));
        line.send(&FromPhone::Decision {
            id: p::hex(&r.id),
            approve: false,
            sig,
        });
        assert_eq!(asked.join().unwrap().0, "no");
    }
    let (answer, took) = ask(&pc).join().unwrap();
    assert_eq!(answer, "no");
    assert!(took < Duration::from_secs(2), "a fifth request was sent");
}

#[test]
fn the_local_socket_checks_the_caller() {
    let stranger = pc_with(Access {
        ask: u32::MAX,
        manage: u32::MAX,
    });
    assert_eq!(ask(&stranger).join().unwrap().0, "");
    let polkit = pc();
    for command in ["pair alex", "unpair", "status"] {
        assert_eq!(ask_as(&polkit, command).join().unwrap().0, "not allowed");
    }
}

#[test]
fn a_phone_on_tcp_gets_the_same_checks() {
    let pc = pc();
    let phone = Phone::paired(&pc);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let state = pc.state.clone();
    std::thread::spawn(move || serve_tcp(listener, state));

    let stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(12)))
        .unwrap();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut receive = move || {
        let mut text = String::new();
        reader.read_line(&mut text).unwrap();
        serde_json::from_str::<ToPhone>(&text).unwrap()
    };
    let send = |message: &FromPhone| {
        writeln!(&stream, "{}", serde_json::to_string(message).unwrap()).unwrap();
    };
    let ToPhone::Hello { server, nonce, .. } = receive() else {
        panic!("no hello")
    };
    let (server, nonce) = (p::unhex(&server).unwrap(), p::unhex(&nonce).unwrap());
    let mine = p::random32();
    send(&FromPhone::Auth {
        link: p::hex(&p::public_bytes(phone.link.verifying_key())),
        nonce: p::hex(&mine),
        sig: p::sign(&phone.link, &p::auth_message(&server, &nonce, &mine)),
    });
    assert!(matches!(receive(), ToPhone::Ready { .. }));

    let asked = ask(&pc);
    let ToPhone::Request { id, host, user, .. } = receive() else {
        panic!("no request")
    };
    send(&FromPhone::Seen { id: id.clone() });
    let raw = p::unhex(&id).unwrap();
    let sig = p::sign(
        &phone.approve,
        &p::approve_message(&server, &raw, &host, &user),
    );
    send(&FromPhone::Decision {
        id,
        approve: true,
        sig,
    });
    assert_eq!(asked.join().unwrap().0, "yes");
}
