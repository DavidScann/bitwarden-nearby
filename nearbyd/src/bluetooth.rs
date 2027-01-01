//! BlueZ owns the RFCOMM listener and passes a connected socket over the system bus.
//! Bluetooth pairing gates transport only. Every peer still authenticates to nearbyd.
use crate::{server::serve_phone, state::State};
use dbus::arg::{PropMap, Variant};
use dbus::blocking::Connection;
use dbus::message::MatchRule;
use dbus::{Message, Path};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::HashMap;
use std::io;
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Weak};
use std::time::Duration;

const UUID: &str = "37457a6a-198d-4fb6-8a4a-504790364cd4";
const PROFILE: &str = "/local/nearby/approve";
const BLUEZ: &str = "org.bluez";
const BUS: &str = "org.freedesktop.DBus";
const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_CONNECTIONS: usize = 16;
const BTPROTO_RFCOMM: i32 = 3;

fn options() -> PropMap {
    let mut opts = PropMap::new();
    opts.insert(
        "Name".into(),
        Variant(Box::new("Nearby Approve".to_owned())),
    );
    opts.insert("Role".into(), Variant(Box::new("server".to_owned())));
    // Zero asks BlueZ to select a free channel and publish it via SDP.
    opts.insert("Channel".into(), Variant(Box::new(0u16)));
    opts.insert("RequireAuthentication".into(), Variant(Box::new(true)));
    opts.insert("RequireAuthorization".into(), Variant(Box::new(true)));
    opts
}

#[derive(Default)]
struct Connections(HashMap<String, Weak<Socket>>);

impl Connections {
    fn accept(&mut self, msg: &Message, state: &Arc<State>) -> io::Result<()> {
        let (device, fd, _) = msg
            .read3::<Path, OwnedFd, PropMap>()
            .map_err(io::Error::other)?;
        let stream = Arc::new(Socket::from(fd));
        check_socket(&stream)?;
        self.0.retain(|_, s| s.strong_count() > 0);
        if self.0.len() >= MAX_CONNECTIONS || self.0.contains_key(&*device) {
            return Err(io::Error::other("busy"));
        }
        self.0.insert(device.to_string(), Arc::downgrade(&stream));
        let state = state.clone();
        std::thread::Builder::new()
            .name("phone".into())
            .spawn(move || {
                let _ = serve_phone(&stream, &state);
                // BlueZ may still hold a duplicate descriptor.
                let _ = stream.shutdown(Shutdown::Both);
            })?;
        Ok(())
    }

    fn disconnect(&mut self, device: &str) {
        if let Some(stream) = self.0.remove(device).and_then(|s| s.upgrade()) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

fn check_socket(stream: &Socket) -> io::Result<()> {
    if stream.domain()? != Domain::from(libc::AF_BLUETOOTH)
        || stream.r#type()? != Type::STREAM
        || stream.protocol()? != Some(Protocol::from(BTPROTO_RFCOMM))
    {
        return Err(io::Error::other("expected an RFCOMM socket"));
    }
    Ok(())
}

pub fn serve(state: Arc<State>) -> io::Result<()> {
    let conn = Connection::new_system().map_err(io::Error::other)?;
    // On a bluetoothd restart the profile disappears. Exit so systemd registers
    // a fresh profile and all pending requests are discarded with the old one.
    let changed = MatchRule::new_signal(BUS, "NameOwnerChanged").with_strict_sender(BUS);
    conn.add_match_no_cb(&format!("{},arg0='org.bluez'", changed.match_str()))
        .map_err(io::Error::other)?;
    let (owner,): (String,) = conn
        .with_proxy(BUS, "/org/freedesktop/DBus", TIMEOUT)
        .method_call(BUS, "GetNameOwner", (BLUEZ,))
        .map_err(io::Error::other)?;
    let calls = MatchRule::new_method_call()
        .with_strict_sender(owner)
        .with_path(PROFILE)
        .with_interface("org.bluez.Profile1");
    let (): () = conn
        .with_proxy(BLUEZ, "/org/bluez", TIMEOUT)
        .method_call(
            "org.bluez.ProfileManager1",
            "RegisterProfile",
            (Path::from(PROFILE), UUID, options()),
        )
        .map_err(io::Error::other)?;
    eprintln!("registered Bluetooth RFCOMM profile");
    let mut peers = Connections::default();
    let channel = conn.channel();
    loop {
        let Some(msg) = channel
            .blocking_pop_message(Duration::from_secs(60))
            .map_err(io::Error::other)?
        else {
            continue;
        };
        if changed.matches(&msg) && msg.get1::<&str>() == Some(BLUEZ) {
            return Err(io::Error::other("BlueZ owner changed"));
        }
        if !calls.matches(&msg) {
            if let Some(reply) = dbus::channel::default_reply(&msg) {
                let _ = channel.send(reply);
            }
            continue;
        }
        let ok = match msg.member().as_deref() {
            Some("NewConnection") => peers.accept(&msg, &state).is_ok(),
            Some("RequestDisconnection") => msg.get1::<Path>().is_some_and(|device| {
                peers.disconnect(&device);
                true
            }),
            Some("Release") => return Err(io::Error::other("BlueZ released the profile")),
            _ => false,
        };
        if !msg.get_no_reply() {
            let reply = if ok {
                msg.method_return()
            } else {
                msg.error(
                    &"org.bluez.Error.Rejected".into(),
                    c"Unavailable or invalid connection",
                )
            };
            channel
                .send(reply)
                .map_err(|_| io::Error::other("D-Bus reply failed"))?;
            channel.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::net::UnixStream;

    #[test]
    fn non_bluetooth_descriptors_are_rejected() {
        let (stream, _peer) = UnixStream::pair().unwrap();
        assert!(check_socket(&stream.into()).is_err());
    }

    #[test]
    fn disconnect_only_closes_the_requested_device() {
        let (stream, mut peer) = UnixStream::pair().unwrap();
        let stream = Arc::new(Socket::from(stream));
        let mut devices = Connections::default();
        devices.0.insert("phone".into(), Arc::downgrade(&stream));
        devices.disconnect("other");
        assert!(devices.0.contains_key("phone"));
        devices.disconnect("phone");
        peer.set_read_timeout(Some(TIMEOUT)).unwrap();
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
        assert!(devices.0.is_empty());
    }

    #[test]
    fn profile_matches_android_and_requires_pairing() {
        let android =
            include_str!("../../android/app/src/main/kotlin/local/nearby/approve/Line.kt");
        assert!(android.contains(UUID));
        let opts = options();
        assert_eq!(opts["RequireAuthentication"].0.as_u64(), Some(1));
        assert_eq!(opts["RequireAuthorization"].0.as_u64(), Some(1));
        assert_eq!(opts["Role"].0.as_str(), Some("server"));
    }
}
