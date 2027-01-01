//! Runs the service unprivileged for tests: `trial DIR`, then talk to DIR/s as
//! the same user. Uses the real Bluetooth adapter and disposable state.
use nearbyd::server::{Access, serve_local};
use nearbyd::state::State;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;

fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: trial DIR"));
    std::fs::create_dir_all(&dir)?;
    let uid = std::fs::metadata("/proc/self")?.uid();
    let state = Arc::new(State::load(&dir, "trial-pc".into())?);
    let _ = std::fs::remove_file(dir.join("s"));
    let local = UnixListener::bind(dir.join("s"))?;
    let copy = state.clone();
    std::thread::spawn(move || {
        serve_local(
            local,
            copy,
            Access {
                ask: uid,
                manage: uid,
            },
        )
    });
    nearbyd::bluetooth::serve(state)
}
