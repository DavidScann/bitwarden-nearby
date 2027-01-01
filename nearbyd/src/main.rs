use nearbyd::server::{Access, serve_local};
use nearbyd::state::State;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

const SOCKET: &str = "/run/bitwarden-nearby/nearbyd.sock";
const STATE: &str = "/var/lib/bitwarden-nearby";
const USAGE: &str = "Usage: nearbyd serve | ask USER | pair USER | unpair | status";

fn uid_of(name: &str) -> Option<u32> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    let line = passwd.lines().find(|l| l.split(':').next() == Some(name))?;
    line.split(':').nth(2)?.parse().ok()
}

fn serve() -> io::Result<()> {
    let ask = uid_of("polkitd").ok_or_else(|| io::Error::other("no polkitd account"))?;
    let host = std::fs::read_to_string("/etc/hostname")?.trim().to_owned();
    let state = Arc::new(State::load(Path::new(STATE), host)?);
    let _ = std::fs::remove_file(SOCKET);
    let local = UnixListener::bind(SOCKET)?;
    // Anyone may connect. serve_local checks the caller's uid.
    std::fs::set_permissions(SOCKET, std::fs::Permissions::from_mode(0o666))?;
    eprintln!("ready, {}", state.status());
    let copy = state.clone();
    std::thread::spawn(move || serve_local(local, copy, Access { ask, manage: 0 }));
    nearbyd::bluetooth::serve(state)
}

fn command(line: &str) -> io::Result<BufReader<UnixStream>> {
    let mut stream = UnixStream::connect(SOCKET)?;
    writeln!(stream, "{line}")?;
    Ok(BufReader::new(stream))
}

fn pair(user: &str) -> io::Result<()> {
    let mut reply = command(&format!("pair {user}"))?;
    let mut line = String::new();
    reply.read_line(&mut line)?;
    let [host, key, secret] = line.split_whitespace().collect::<Vec<_>>()[..] else {
        return Err(io::Error::other(line));
    };
    println!("bwnearby://pair?v=2&n={host}&k={key}&s={secret}");
    io::stdout().flush()?;
    line.clear();
    reply.read_line(&mut line)?;
    println!("{}", line.trim());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["serve"] => serve(),
        // Only an explicit approval lets the Bitwarden-only Polkit rule return YES.
        ["ask", user] => {
            let mut line = String::new();
            let asked = command(&format!("ask {user}")).and_then(|mut r| r.read_line(&mut line));
            return if asked.is_ok() && line == "yes\n" {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        ["pair", user] => pair(user),
        ["unpair"] | ["status"] => {
            command(args[0]).and_then(|r| r.lines().try_for_each(|l| l.map(|l| println!("{l}"))))
        }
        _ => Err(io::Error::other(USAGE)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
