mod app;
mod auth;
mod autostart;
mod cli;
mod desktop;
mod output;
mod process;
mod profile;
mod service;
mod skills;

use app::execute;
use clap::Parser;
use cli::Cli;
use output::color_enabled;
use std::ffi::OsString;
use std::io::{self, IsTerminal};

const COMMANDS: &[&str] = &[
    "create", "list", "services", "auth", "show", "run", "desktop", "service", "exec", "skills",
    "clone", "remove", "doctor", "help",
];

// Accept `opencode-profile PROFILE COMMAND ...` and rewrite it to the canonical
// `COMMAND PROFILE ...` shape before clap parses it.
fn normalize_args(args: Vec<OsString>) -> Vec<OsString> {
    if args.len() < 3 {
        return args;
    }
    let Some(profile) = args[1].to_str().map(str::to_string) else {
        return args;
    };
    let Some(action) = args[2].to_str().map(str::to_string) else {
        return args;
    };
    if profile.starts_with('-') || COMMANDS.contains(&profile.as_str()) {
        return args;
    }
    if !matches!(
        action.as_str(),
        "show" | "run" | "desktop" | "service" | "exec" | "skills"
    ) {
        return args;
    }
    let mut iter = args.into_iter();
    let mut rewritten = Vec::new();
    rewritten.push(iter.next().unwrap());
    iter.next();
    iter.next();
    rewritten.push(OsString::from(action));
    rewritten.push(OsString::from(profile));
    rewritten.extend(iter);
    rewritten
}

fn main() {
    let code = match execute(Cli::parse_from(normalize_args(
        std::env::args_os().collect(),
    ))) {
        Ok(code) => code,
        Err(error) => {
            let label = if color_enabled(io::stderr().is_terminal()) {
                "\x1b[31mError:\x1b[0m"
            } else {
                "Error:"
            };
            eprintln!("{label} {error:#}");
            1
        }
    };
    std::process::exit(code);
}
