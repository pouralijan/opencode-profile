use crate::cli::{Action, Cli, XdgIgnoreAction};
use crate::output::{print_output, print_profiles, print_table, print_table_three};
use crate::process::{exec, run};
use crate::profile::{Profile, Roots};
use anyhow::{bail, Context, Result};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::Path;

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
                &[
                    ("data", &profile.data, &data),
                    ("cache", &profile.cache, &cache),
                    ("state", &profile.state, &state),
                    ("config", &profile.config, &config),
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

fn safe_profile_root(label: &str, path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            bail!("Refusing unsafe profile {label} root: {}", path.display());
        }
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn validate_app_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 128
        || name == "."
        || name == ".."
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
    {
        bail!("Invalid application name: {name:?}");
    }
    Ok(())
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                return 0;
            };
            if meta.file_type().is_dir() {
                dir_size(&path)
            } else if meta.file_type().is_file() {
                meta.len()
            } else {
                0
            }
        })
        .sum()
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
    let roots = [
        ("config", &profile.config),
        ("data", &profile.data),
        ("state", &profile.state),
        ("cache", &profile.cache),
    ];
    let mut entries = Vec::new();
    for (label, root) in roots {
        if !safe_profile_root(label, root)? {
            continue;
        }
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            entries.push((label, name.to_string(), dir_size(&path)));
        }
    }
    entries.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.cmp(b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    let rows = entries
        .iter()
        .map(|(root, app, size)| [root.to_string(), app.clone(), human_size(*size)])
        .collect();
    print_table_three(["Root", "Application", "Size"], rows);
    Ok(())
}

fn clean(selections: &[(&str, &std::path::Path, &Vec<String>)], yes: bool) -> Result<()> {
    let mut targets = Vec::new();
    for (label, root, apps) in selections {
        if apps.is_empty() {
            continue;
        }
        if !safe_profile_root(label, root)? {
            bail!("Profile {} root not found: {}", label, root.display());
        }
        for app in *apps {
            validate_app_name(app)?;
            let path = root.join(app);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                    bail!("Refusing unsafe application directory: {}", path.display());
                }
                Ok(_) => targets.push((*label, app.as_str(), path)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    bail!("Application '{app}' not found under profile {label} root");
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    if targets.is_empty() {
        bail!("Select at least one --data, --cache, --state, or --config application");
    }
    if !yes {
        print_table_three(
            ["Root", "Application", "Action"],
            targets
                .iter()
                .map(|(root, app, _)| {
                    [
                        (*root).to_string(),
                        (*app).to_string(),
                        "○ would remove".to_string(),
                    ]
                })
                .collect(),
        );
        return Ok(());
    }
    for (_, _, path) in &targets {
        remove_tree(path).with_context(|| {
            format!(
                "Removing {}. If a tool uses subordinate UIDs (for example rootless Podman containers), run its reset command (for example `podman system reset --force` inside the profile environment) before cleaning",
                path.display()
            )
        })?;
    }
    print_table_three(
        ["Root", "Application", "Action"],
        targets
            .iter()
            .map(|(root, app, _)| {
                [
                    (*root).to_string(),
                    (*app).to_string(),
                    "✓ removed".to_string(),
                ]
            })
            .collect(),
    );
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

fn remove_tree(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fn unlock(path: &Path) -> Result<()> {
            let meta = fs::symlink_metadata(path)
                .with_context(|| format!("Inspecting {}", path.display()))?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Ok(());
            }
            let mode = meta.permissions().mode();
            if mode & 0o700 != 0o700 {
                fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700))
                    .with_context(|| format!("Unlocking {}", path.display()))?;
            }
            for entry in
                fs::read_dir(path).with_context(|| format!("Reading {}", path.display()))?
            {
                unlock(&entry?.path())?;
            }
            Ok(())
        }
        unlock(path)?;
    }
    fs::remove_dir_all(path).with_context(|| format!("Deleting {}", path.display()))
}
