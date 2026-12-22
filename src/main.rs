mod approval;

use std::{
    io::{self, Write},
    process::ExitCode,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use approval::{ACTION, Decision, DummyVault, LIFETIME, SimulatedPhone};

fn main() -> io::Result<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    if args.next().is_some() || mode.as_ref().is_some_and(|arg| arg != "demo") {
        eprintln!("Usage: bitwarden-nearby [demo]");
        return Ok(ExitCode::from(2));
    }

    println!("SIMULATION ONLY • No Bitwarden connection. Never enter a password.");
    let phone = SimulatedPhone::new();
    let mut vault = DummyVault::locked(phone.public_key());
    if mode.is_some() {
        demo(&mut vault, &phone);
    } else {
        interactive(&mut vault, &phone)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn interactive(vault: &mut DummyVault, phone: &SimulatedPhone) -> io::Result<()> {
    let start = Instant::now();
    let request = vault.request(true, start).expect("fresh simulated session");
    println!("Browser  | {ACTION}. Phone discovered. Vault still locked.");
    println!(
        "Android  | {ACTION}? Simulate a fingerprint within {} seconds.",
        LIFETIME.as_secs()
    );
    print!("Type 'approve' or 'deny' (Enter cancels): ");
    io::stdout().flush()?;

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let result = io::stdin().read_line(&mut line).map(|_| match line.trim() {
            "approve" => Some(Decision::Approved),
            "deny" => Some(Decision::Denied),
            _ => None,
        });
        let _ = tx.send(result);
    });
    match rx.recv_timeout(LIFETIME.saturating_sub(start.elapsed())) {
        Ok(Ok(Some(decision))) => {
            let reply = phone.answer(request, decision);
            match vault.receive(&reply, Instant::now()) {
                Ok(()) => println!("Browser  | Dummy vault unlocked for this run only."),
                Err(reason) => println!("Browser  | {reason:?}. Dummy vault locked."),
            }
        }
        Ok(Err(error)) => return Err(error),
        other => {
            vault.lock();
            let reason = match other {
                Err(mpsc::RecvTimeoutError::Timeout) => "Expired",
                _ => "Cancelled",
            };
            println!("\nBrowser  | {reason}. Dummy vault locked.");
        }
    }
    if !vault.is_unlocked() {
        println!("Fallback | Use the master password only in Bitwarden itself.");
    }
    Ok(())
}

fn demo(vault: &mut DummyVault, phone: &SimulatedPhone) {
    println!("Scripted decisions with a simulated clock. Each row starts locked.");
    let mut now = Instant::now();
    for (label, decision, delay) in [
        ("Deny", Decision::Denied, Duration::ZERO),
        ("Approve at deadline", Decision::Approved, LIFETIME),
        ("Approve immediately", Decision::Approved, Duration::ZERO),
    ] {
        vault.lock();
        let request = vault.request(true, now).expect("locked demo vault");
        let reply = phone.answer(request, decision);
        now += delay;
        if report(vault, label, &reply, now) {
            vault.lock();
            report(vault, "Replay after re-lock", &reply, now);
        }
    }
}

fn report(vault: &mut DummyVault, label: &str, reply: &approval::Reply, now: Instant) -> bool {
    let result = vault.receive(reply, now);
    let status = if vault.is_unlocked() {
        "unlocked"
    } else {
        "locked"
    };
    println!("{label:<22} {result:?} • dummy vault {status}");
    result.is_ok()
}
