//! Sockets: phones over RFCOMM or TCP, the Polkit helper and administrator over Unix.
use crate::protocol::{self as p, FromPhone, ToPhone};
use crate::state::{PAIRING, State};
use socket2::Socket;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const MAX_LINE: u64 = 4096;
const MAX_CONNECTIONS: usize = 16;
const HANDSHAKE: Duration = Duration::from_secs(8);
const PING: Duration = Duration::from_secs(120);

/// Who may use the Unix socket for what, decided by the kernel-reported uid.
#[derive(Clone, Copy)]
pub struct Access {
    /// May ask for an approval. Polkit's own account.
    pub ask: u32,
    /// May pair and unpair. Root.
    pub manage: u32,
}

fn read_line(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    let n = reader.by_ref().take(MAX_LINE).read_line(&mut line)?;
    match (n, line.ends_with('\n')) {
        (0, _) => Ok(None),
        (_, true) => Ok(Some(line)),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "line too long")),
    }
}

fn write_line(mut stream: &Socket, message: &ToPhone) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    stream.write_all(&line)
}

/// Wi-Fi mode. Anyone on the network can connect, so connections are capped and
/// each one has to authenticate like a Bluetooth peer.
pub fn serve_tcp(listener: TcpListener, state: Arc<State>) {
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if open.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            continue;
        }
        open.fetch_add(1, Ordering::SeqCst);
        let (state, open) = (state.clone(), open.clone());
        std::thread::spawn(move || {
            let _ = serve_phone(&stream.into(), &state);
            open.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// A blocking stream from BlueZ or TCP, or a socket pair in tests.
pub fn serve_phone(stream: &Socket, state: &Arc<State>) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    // Pairing includes a fingerprint prompt, so allow it more time.
    stream.set_read_timeout(Some(if state.pairing_open() {
        PAIRING
    } else {
        HANDSHAKE
    }))?;
    let nonce = p::random32();
    write_line(
        stream,
        &ToPhone::Hello {
            v: 1,
            server: p::hex(&state.server),
            nonce: p::hex(&nonce),
        },
    )?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let Some(line) = read_line(&mut reader)? else {
        return Ok(());
    };
    let message: FromPhone = serde_json::from_str(&line)?;
    let generation = match &message {
        FromPhone::Pair { .. } => {
            if let Some(reply) = state.pair(&nonce, &message) {
                write_line(stream, &reply)?;
            }
            return Ok(());
        }
        FromPhone::Auth {
            link,
            nonce: phone_nonce,
            sig,
        } => match state.connect(stream, &nonce, link, phone_nonce, sig) {
            Some(generation) => generation,
            None => return Ok(()),
        },
        _ => return Ok(()),
    };
    // The phone answers every ping, so silence for two intervals means it left.
    eprintln!("paired phone authenticated");
    if let Err(error) = stream.set_read_timeout(Some(PING * 2 + Duration::from_secs(10))) {
        state.disconnect(generation);
        return Err(error);
    }
    let pinger = state.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(PING);
            if !pinger.ping(generation) {
                break;
            }
        }
    });
    let result = (|| -> io::Result<()> {
        while let Some(line) = read_line(&mut reader)? {
            match serde_json::from_str(&line)? {
                FromPhone::Seen { id } => state.seen(&id),
                FromPhone::Decision { id, approve, sig } => state.decide(&id, approve, &sig),
                FromPhone::Pong => {}
                _ => break,
            }
        }
        Ok(())
    })();
    state.disconnect(generation);
    eprintln!("phone session ended");
    result
}

fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    // UnixStream::peer_cred is still unstable, so ask the kernel directly.
    #[repr(C)]
    struct Ucred {
        pid: i32,
        uid: u32,
        gid: u32,
    }
    unsafe extern "C" {
        fn getsockopt(fd: i32, level: i32, name: i32, value: *mut Ucred, len: *mut u32) -> i32;
    }
    const SOL_SOCKET: i32 = 1;
    const SO_PEERCRED: i32 = 17;
    let mut cred = Ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = size_of::<Ucred>() as u32;
    // SAFETY: cred and len are valid for writes and len holds cred's size.
    let result = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_SOCKET,
            SO_PEERCRED,
            &mut cred,
            &mut len,
        )
    };
    if result == 0 && len as usize == size_of::<Ucred>() {
        Ok(cred.uid)
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn serve_local(listener: UnixListener, state: Arc<State>, access: Access) {
    for stream in listener.incoming().flatten() {
        let state = state.clone();
        std::thread::spawn(move || {
            let _ = serve_command(stream, &state, access);
        });
    }
}

fn serve_command(mut stream: UnixStream, state: &State, access: Access) -> io::Result<()> {
    let uid = peer_uid(&stream)?;
    if uid != access.ask && uid != access.manage {
        return Ok(());
    }
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let Some(line) = read_line(&mut BufReader::new(stream.try_clone()?))? else {
        return Ok(());
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    match words[..] {
        ["ask", user] if uid == access.ask => {
            let answer = if state.ask(user) { "yes\n" } else { "no\n" };
            stream.write_all(answer.as_bytes())
        }
        ["pair", user] if uid == access.manage => {
            let secret = state.begin_pairing(user);
            let port = state
                .wifi_port
                .map_or(String::new(), |port| format!(" {port}"));
            writeln!(
                stream,
                "{} {} {}{port}",
                state.host,
                p::hex(&state.server),
                p::hex(&secret)
            )?;
            let done = state.wait_paired(&secret);
            writeln!(
                stream,
                "{}",
                if done {
                    state.status()
                } else {
                    "pairing timed out".into()
                }
            )
        }
        ["unpair"] if uid == access.manage => {
            state.unpair()?;
            writeln!(stream, "{}", state.status())
        }
        ["status"] if uid == access.manage => writeln!(stream, "{}", state.status()),
        _ => writeln!(stream, "not allowed"),
    }
}
