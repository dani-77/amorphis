//! Runs a command before the machine suspends, through logind or elogind.
//!
//! This does not depend on the display protocol: the same delay inhibitor
//! covers X11 and Wayland sessions.

use futures_lite::StreamExt;
use std::process::Child;
use std::time::{Duration, Instant};
use zbus::OwnedFd;
use zbus::message::Type;
use zbus::{Connection, MessageStream, connection::Builder};

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const TIMEOUT: Duration = Duration::from_secs(3);
/// How long a command that keeps running, as lockers do, can hold the suspend
/// back. It has to stay below logind's InhibitDelayMaxSec (5 s by default).
const GRACE: Duration = Duration::from_secs(2);

pub fn listen(command: String) -> Result<(), String> {
    std::thread::Builder::new()
        .name("amorphis-suspend".into())
        .spawn(move || {
            if let Err(error) = zbus::block_on(serve(&command)) {
                eprintln!("amorphis-idle: suspend command unavailable: {error}");
            }
        })
        .map_err(|error| format!("suspend worker: {error}"))?;
    Ok(())
}

async fn serve(command: &str) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Builder::system().method_timeout(TIMEOUT).build().await?;
    // Subscribe before taking the inhibitor, so no suspend is missed.
    let rule = zbus::MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)
        .path(PATH)
        .interface(MANAGER)
        .member("PrepareForSleep")
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, &connection, None).await?;
    let mut inhibitor = Some(inhibit(&connection).await?);
    while let Some(message) = signals.next().await {
        let sleeping: bool = message?.body().deserialize()?;
        if sleeping {
            before_sleep(command);
            // Closing the descriptor lets the suspend go ahead.
            inhibitor = None;
        } else if inhibitor.is_none() {
            inhibitor = Some(inhibit(&connection).await?);
        }
    }
    Err("system bus disconnected".into())
}

async fn inhibit(connection: &Connection) -> zbus::Result<OwnedFd> {
    connection
        .call_method(
            Some(SERVICE),
            PATH,
            Some(MANAGER),
            "Inhibit",
            &("sleep", "amorphis-idle", "Lock before suspending", "delay"),
        )
        .await?
        .body()
        .deserialize()
}

/// Returns when the command exits or after `GRACE`, whichever comes first.
fn before_sleep(command: &str) {
    let Some(mut child) = super::launch(command) else {
        return;
    };
    if !exited_within(&mut child, GRACE) {
        super::reap(command, child);
    }
}

fn exited_within(child: &mut Child, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    eprintln!("amorphis-idle: suspend command exited with {status}");
                }
                return true;
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_short_commands_but_not_for_lockers() {
        let mut short = super::super::launch("true").unwrap();
        assert!(exited_within(&mut short, Duration::from_secs(5)));

        let mut locker = super::super::launch("exec sleep 30").unwrap();
        let started = Instant::now();
        assert!(!exited_within(&mut locker, Duration::from_millis(200)));
        assert!(started.elapsed() < Duration::from_secs(5));
        locker.kill().unwrap();
        locker.wait().unwrap();
    }
}
