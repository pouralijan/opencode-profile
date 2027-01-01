use crate::cli::{Action, Cli, EnvAction, XdgIgnoreAction};
use crate::output::{print_output, print_profiles, print_table, print_table_three};
use crate::process::{exec, run};
use crate::profile::{Profile, Roots};
use crate::profile_env;
use anyhow::{bail, Result};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};

mod app_dirs;

pub(crate) fn execute(cli: Cli) -> Result<i32> {
    let roots = Roots::new()?;
    match cli.command {
        Action::Create { name } => {
            let profile = roots.profile(&name)?;
            profile.create()?;
            print_output(&format!("✓ Created {name}"));
        }
        Action::List => {
            print_profiles(&roots)?;
        }
        Action::Auth => crate::auth::overview(&roots),
        Action::Services => {
            let mut rows = Vec::new();
            for name in roots.names()? {
                let profile = roots.profile(&name)?;
                rows.push([
                    name,
                    crate::service::snapshot(&profile).into(),
                    crate::autostart::snapshot(&profile).into(),
                ]);
            }
            crate::output::print_services(rows);
        }
        Action::Show { name } => {
            let profile = roots.profile(&name)?;
            if !profile.exists() {
                bail!("Profile '{name}' not found");
            }
            print_table(
                ["Field", "Value"],
                vec![
                    ["◈ Name".into(), name],
                    ["● Status".into(), profile.status().into()],
                    ["⚙ Config".into(), profile.config.display().to_string()],
                    ["▤ Data".into(), profile.data.display().to_string()],
                    ["◷ State".into(), profile.state.display().to_string()],
                    ["↻ Cache".into(), profile.cache.display().to_string()],
                    [
                        "⚙ CLI preferences".into(),
                        profile
                            .config
                            .join(".xdg/opencode/cli.json")
                            .display()
                            .to_string(),
                    ],
                ],
            );
        }
        Action::Apps { name } => {
            let profile = roots.profile(&name)?;
            if !profile.exists() {
                bail!("Profile '{name}' not found");
            }
            print_apps(&profile)?;
        }
        Action::Clean {
            name,
            data,
            cache,
            state,
            config,
            yes,
        } => {
            let profile = roots.profile(&name)?;
            if !profile.exists() {
                bail!("Profile '{name}' not found");
            }
            clean(
                &profile,
                &[
                    (app_dirs::Root::Data, &data),
                    (app_dirs::Root::Cache, &cache),
                    (app_dirs::Root::State, &state),
                    (app_dirs::Root::Config, &config),
                ],
                yes,
            )?;
        }
        Action::Run { name, args } => return run(&roots.profile(&name)?, args),
        Action::Desktop {
            name,
            manual,
            experimental_auto_add: _,
        } => return crate::process::desktop(&roots.profile(&name)?, !manual),
        Action::Exec { name, args } => return exec(&roots.profile(&name)?, args),
        Action::Env { name, action } => profile_env_command(&roots.profile(&name)?, action)?,
        Action::Skills { args } => crate::skills::command(&roots, &args)?,
        Action::XdgIgnore { name, action } => {
            let profile = roots.profile(&name)?;
            if !profile.exists() {
                bail!("Profile '{name}' not found");
            }
            xdg_ignore(&profile, action)?;
        }
        Action::Service { name, action } => {
            return crate::service::operate(&roots.profile(&name)?, action);
        }
        Action::Clone {
            source,
            destination,
        } => {
            let src = roots.profile(&source)?;
            src.require_config()?;
            let dst = roots.profile(&destination)?;
            if dst.exists() {
                bail!("Profile '{destination}' already exists");
            }
            let settings = src.safe_settings()?;
            dst.create()?;
            fs::write(
                dst.config.join("opencode.json"),
                serde_json::to_vec_pretty(&settings)?,
            )?;
            print_output(&format!("✓ Cloned safe settings from {source} to {destination}; credentials and data were not copied"));
        }
        Action::Remove { name, yes } => {
            let profile = roots.profile(&name)?;
            if !profile.exists() {
                bail!("Profile '{name}' not found");
            }
            if !yes {
                if !io::stdin().is_terminal() {
                    bail!("Removal requires --yes without an interactive terminal");
                }
                print!("Delete profile '{name}' config, data, state and cache? Type profile name to confirm: ");
                io::stdout().flush()?;
                let mut input = String::new();
                io::stdin().read_line(&mut input)?;
                if input.trim() != name {
                    bail!("Removal cancelled");
                }
            }
            crate::autostart::remove_profile(&profile)?;
            print_output(&format!("✓ Removed {name}"));
        }
        Action::Doctor => {
            let found = env::var_os("PATH")
                .into_iter()
                .flat_map(|paths| env::split_paths(&paths).collect::<Vec<_>>())
                .map(|dir| dir.join("opencode"))
                .find(|path| path.is_file());
            print_table(
                ["Check", "Value"],
                vec![
                    [
                        "⚙ opencode".into(),
                        found.map_or_else(
                            || "⚠ not found in PATH".to_string(),
                            |p| p.display().to_string(),
                        ),
                    ],
                    ["⚙ Config root".into(), roots.config.display().to_string()],
                    ["▤ Data root".into(), roots.data.display().to_string()],
                    ["◷ State root".into(), roots.state.display().to_string()],
                    ["↻ Cache root".into(), roots.cache.display().to_string()],
                ],
            );
            print_profiles(&roots)?;
            print_output("ⓘ Auth: unverified; check inside each profile with `opencode-profile run NAME auth list`");
        }
    }
    Ok(0)
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn print_apps(profile: &Profile) -> Result<()> {
    let rows = app_dirs::list(profile)?
        .into_iter()
        .map(|(root, app, size)| [root.to_string(), app, human_size(size)])
        .collect();
    print_table_three(["Root", "Application", "Size"], rows);
    Ok(())
}

fn clean(profile: &Profile, selections: &[(app_dirs::Root, &[String])], yes: bool) -> Result<()> {
    let targets = app_dirs::clean(profile, selections, yes)?;
    let action = if yes {
        "✓ removed"
    } else {
        "○ would remove"
    };
    print_table_three(
        ["Root", "Application", "Action"],
        targets
            .into_iter()
            .map(|(root, app)| [root.to_string(), app.to_string(), action.to_string()])
            .collect(),
    );
    Ok(())
}

fn profile_env_command(profile: &Profile, action: EnvAction) -> Result<()> {
    match action {
        EnvAction::List => {
            for key in profile_env::load(profile)?.into_keys() {
                println!("{key}");
            }
        }
        EnvAction::Add { key, value } => {
            let value = match value {
                Some(value) => value,
                None => {
                    profile.require_config()?;
                    let mut value = String::new();
                    let stdin = io::stdin();
                    if stdin.is_terminal() || stdin.lock().read_to_string(&mut value)? == 0 {
                        bail!("Supply VALUE or provide a value on redirected stdin");
                    }
                    if let Some(line) = value.strip_suffix('\n') {
                        value.truncate(line.strip_suffix('\r').unwrap_or(line).len());
                    }
                    value
                }
            };
            profile_env::set(profile, &key, &value)?;
            print_output(&format!("✓ Set {key}"));
        }
        EnvAction::Remove { key } => {
            if profile_env::remove(profile, &key)? {
                print_output(&format!("✓ Removed {key}"));
            }
        }
    }
    Ok(())
}

fn xdg_ignore(profile: &Profile, action: Option<XdgIgnoreAction>) -> Result<()> {
    profile.require_config()?;
    let mut tools = profile.xdg_ignore()?;
    match action.unwrap_or(XdgIgnoreAction::Show) {
        XdgIgnoreAction::Show => {
            if tools.is_empty() {
                print_output("No tools ignore profile XDG homes");
            } else {
                print_table(
                    ["◈ Profile", "◈ Ignored tool"],
                    tools
                        .into_iter()
                        .map(|tool| [profile.name.clone(), tool])
                        .collect(),
                );
            }
        }
        XdgIgnoreAction::Add { tools: names } => {
            for name in &names {
                crate::profile::validate_xdg_tool(name)?;
            }
            let mut added = Vec::new();
            for name in names {
                if !tools.contains(&name) {
                    tools.push(name.clone());
                    added.push(name);
                }
            }
            if !added.is_empty() {
                profile.set_xdg_ignore(&tools)?;
                print_output(&format!("✓ Added xdg_ignore: {}", added.join(", ")));
            } else {
                print_output("Already ignored; no changes");
            }
            print_output(&format!(
                "Restart the profile service to apply: opencode-profile service {} restart",
                profile.name
            ));
        }
        XdgIgnoreAction::Remove { tools: names } => {
            let missing: Vec<String> = names
                .iter()
                .filter(|name| !tools.contains(name))
                .cloned()
                .collect();
            if !missing.is_empty() {
                bail!("Not ignored: {}", missing.join(", "));
            }
            let before = tools.len();
            tools.retain(|tool| !names.contains(tool));
            if tools.len() != before {
                profile.set_xdg_ignore(&tools)?;
                print_output(&format!("✓ Removed xdg_ignore: {}", names.join(", ")));
            } else {
                print_output("No changes");
            }
            print_output(&format!(
                "Restart the profile service to apply: opencode-profile service {} restart",
                profile.name
            ));
        }
    }
    Ok(())
}
