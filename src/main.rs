//! kilna-plugin-youtube: puts kilna releases out on YouTube.
//!
//! A kilna publishing plugin: an executable named `kilna-plugin-*`, run once
//! per call. `--manifest` names the platform; `run` reads one call from
//! stdin - `sign_in`, `check`, `publish` and the rest the manifest offers -
//! and answers on stdout. A space signs in to its channel through the person's own Google Cloud project;
//! the sign-in and the day's quota are kept in the folders kilna hands the
//! plugin, never in the space.

mod api;
mod auth;
mod browser;
mod comments;
mod cover;
mod journal;
mod links;
mod numbers;
mod pages;
mod pins;
mod playlists;
mod protocol;
mod publish;
mod quota;
mod release;
mod standing;
mod text;
mod words;
mod youtube;

use std::io::Read;
use std::process::ExitCode;

use protocol::{Invocation, Outcome};
use words::Words;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--manifest") => {
            println!("{}", protocol::manifest());
            ExitCode::SUCCESS
        }
        Some("run") => match serde_json::to_string(&run()) {
            Ok(line) => {
                println!("{line}");
                ExitCode::SUCCESS
            }
            Err(cause) => {
                eprintln!("could not write the outcome: {cause}");
                ExitCode::FAILURE
            }
        },
        Some("--version") => {
            println!("kilna-plugin-youtube {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!(
                "kilna-plugin-youtube is run by kilna: `--manifest`, or `run` with a call on stdin."
            );
            ExitCode::FAILURE
        }
    }
}

fn run() -> Outcome {
    let mut input = String::new();
    if let Err(cause) = std::io::stdin().read_to_string(&mut input) {
        return Outcome::failed(format!("could not read the call: {cause}"));
    }
    let call: Invocation = match serde_json::from_str(&input) {
        Ok(call) => call,
        Err(cause) => {
            return Outcome::failed(format!("the call is not one kilna makes: {cause}"));
        }
    };
    if call
        .target
        .as_deref()
        .is_some_and(|target| target != "publish")
    {
        let words = Words::of(call.language.as_deref());
        return Outcome::failed(words.unknown(&call.command));
    }
    let mut web = api::Web::new();
    let mut world = publish::World {
        transport: &mut web,
        pause: &std::thread::sleep,
        open: &browser::open,
        tell: &protocol::progress,
        pages: &pages::read,
        comment_pages: &pages::comments,
        now: jiff::Timestamp::now(),
        quota_day: quota::quota_day(),
    };
    publish::run(&call, &mut world)
}
