use crate::profile::Profile;
use anyhow::{bail, Context, Result};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn server_position(args: &[String]) -> Result<Option<usize>> {
    // A caller-selected server, including --server=URL, would defeat profile isolation.
    if args.iter().any(|arg| {
        arg == "--server"
            || arg.starts_with("--server=")
            || arg == "--no-standalone"
            || arg.starts_with("--no-standalone=")
            || arg == "--standalone"
            || arg.starts_with("--standalone=")
    }) {
        bail!("Do not pass --server or --standalone; the launcher manages service isolation");
    }
    let route = args.first().map(String::as_str);
    let position = match route {
        None => Some(0), // Interactive root command.
        Some("run" | "mini" | "models" | "stats" | "api" | "reload") => Some(1),
        Some("auth")
            if matches!(
                args.get(1).map(String::as_str),
                Some("list" | "login" | "logout" | "export" | "import" | "switch")
            ) =>
        {
            Some(2)
        }
        Some("session")
            if matches!(
                args.get(1).map(String::as_str),
                Some("list" | "delete" | "export" | "import")
            ) =>
        {
            Some(2)
        }
        Some("debug") if args.get(1).map(String::as_str) == Some("paths") => None,
        Some(arg) if arg.starts_with('-') && root_options_only(&args) => Some(0),
        _ => bail!(
            "Unsupported OpenCode command: cannot guarantee private service; use a supported route"
        ),
    };
    if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h" | "--version" | "-v") {
        return Ok(None);
    }
    Ok(position)
}

fn root_options_only(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(arg, "--prompt" | "--session" | "-s" | "--log-level") {
            i += 1;
            if i == args.len() {
                return false;
            }
        } else if !matches!(
            arg,
            "--auto" | "--continue" | "-c" | "--help" | "-h" | "--version" | "-v" | "--print-logs"
        ) && !["--prompt=", "--session=", "--log-level="]
            .iter()
            .any(|prefix| arg.starts_with(prefix))
        {
            return false;
        }
        i += 1;
    }
    true
}

pub(crate) fn run(profile: &Profile, args: Vec<String>) -> Result<i32> {
    profile.require_config()?;
    let position = server_position(&args)?;
    let mut args = args;
    let mut command = if let Some(position) = position {
        let (command, url) = crate::service::prepare_client(profile)?;
        args.splice(position..position, ["--server".to_owned(), url]);
        command
    } else {
        child_command(profile, "opencode", ChildPurpose::Runtime)?
    };
    command.args(args);
    launch(&mut command).context("Failed to launch opencode; is it installed and in PATH?")
}

pub(crate) fn desktop(profile: &Profile, experimental: bool) -> Result<i32> {
    let (mut command, url) = crate::service::prepare_desktop(profile, experimental)?;
    if experimental {
        println!(
            "Experimental Desktop 2.4.2 server added/updated for '{}'.",
            profile.name
        );
        println!("Endpoint: {url}");
        println!("Built-in/default server hidden in this private store; profile server visible. Select it manually; full isolation is not guaranteed.");
        println!("Private version-pinned schema; plaintext service password stored with owner-only permissions.");
    } else {
        println!(
            "Assisted Desktop launch for '{}'; attachment is manual.",
            profile.name
        );
        println!("Endpoint: {url}");
        println!("In Desktop: Settings > Servers > Add server.");
        println!(
            "Enter the endpoint above and the password from: {}",
            profile.state.join("opencode/service.json").display()
        );
        println!("Then select the added server.");
        println!(
            "Desktop settings are separate; the profile environment does not guarantee attachment."
        );
    }
    io::stdout().flush()?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .context("Failed to launch opencode-desktop; install it and ensure it is in PATH")?;
    // Reap if we remain alive, without delaying the short-lived launcher.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(0)
}

pub(crate) fn exec(profile: &Profile, args: Vec<String>) -> Result<i32> {
    let mut command = if args.len() == 1 {
        #[cfg(unix)]
        let (shell, flag) = ("sh", "-c");
        #[cfg(not(unix))]
        let (shell, flag) = ("cmd.exe", "/C");
        let mut command = child_command(profile, shell, ChildPurpose::Runtime)?;
        command.args([flag, &args[0]]);
        command
    } else {
        let mut command = child_command(profile, &args[0], ChildPurpose::Runtime)?;
        command.args(&args[1..]);
        command
    };
    launch(&mut command).context("Failed to execute command in profile environment")
}

pub(crate) enum ChildPurpose {
    Runtime,
    ServiceStart,
    ServiceControl,
    SkillsInstaller,
}

pub(crate) fn child_command(
    profile: &Profile,
    program: &str,
    purpose: ChildPurpose,
) -> Result<Command> {
    let vars = match purpose {
        ChildPurpose::Runtime | ChildPurpose::ServiceStart => {
            Some(crate::profile_env::load(profile)?)
        }
        ChildPurpose::ServiceControl | ChildPurpose::SkillsInstaller => None,
    };
    profile.require_config()?;
    for path in [
        &profile.data,
        &profile.state,
        &profile.cache,
        &profile.config.join(".xdg"),
    ] {
        if let Ok(metadata) = fs::symlink_metadata(path) {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                bail!(
                    "Refusing non-directory or symlink profile path: {}",
                    path.display()
                );
            }
        }
    }
    fs::create_dir_all(&profile.data)?;
    fs::create_dir_all(&profile.state)?;
    fs::create_dir_all(&profile.cache)?;
    // XDG_CONFIG_HOME/opencode/cli.json holds CLI preferences, separate from OPENCODE_CONFIG_DIR.
    let xdg_config = profile.config.join(".xdg");
    fs::create_dir_all(xdg_config.join("opencode"))?;
    let ignored = profile.xdg_ignore()?;
    let mut command = Command::new(program);
    command
        .env("OPENCODE_CONFIG_DIR", &profile.config)
        .env("OPENCODE_PROFILE", &profile.name)
        .env("XDG_CONFIG_HOME", xdg_config)
        .env("XDG_DATA_HOME", &profile.data)
        .env("XDG_STATE_HOME", &profile.state)
        .env("XDG_CACHE_HOME", &profile.cache)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if !ignored.is_empty() {
        #[cfg(unix)]
        {
            let dir = install_tool_shims(profile, &ignored)?;
            let mut paths = vec![dir];
            if let Some(path) = env::var_os("PATH") {
                paths.extend(env::split_paths(&path));
            }
            command.env("PATH", env::join_paths(paths)?);
        }
        #[cfg(not(unix))]
        bail!("xdg_ignore profile setting is only supported on Unix");
    }
    if let Some(vars) = vars {
        command.envs(vars);
    }
    Ok(command)
}

#[cfg(unix)]
fn install_tool_shims(profile: &Profile, tools: &[String]) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let dir = profile.state.join("xdg-ignore-bin");
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            bail!("Refusing unsafe tool shim path: {}", dir.display());
        }
        Ok(_) => (),
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(&dir)?,
        Err(e) => return Err(e.into()),
    }
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let keep = name
            .to_str()
            .is_some_and(|name| tools.iter().any(|tool| tool == name));
        if !keep {
            if entry.metadata()?.is_dir() {
                bail!(
                    "Refusing unexpected directory in tool shim path: {}",
                    entry.path().display()
                );
            }
            fs::remove_file(entry.path())?;
        }
    }
    for tool in tools {
        let path = dir.join(tool);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
                bail!("Refusing unsafe tool shim: {}", path.display());
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        fs::write(&path, shim_script(tool, &dir)?)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(dir)
}

#[cfg(unix)]
fn shim_script(tool: &str, dir: &Path) -> Result<String> {
    let dir = dir.to_str().context("Tool shim path must be UTF-8")?;
    let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
    let mut script = String::from("#!/bin/sh\nset -f\n");
    script.push_str(&format!("_shim_dir={}\n", quote(dir)));
    script.push_str("_ifs=$IFS\nIFS=:\n_filtered=\nfor _entry in $PATH; do\n  if [ \"$_entry\" != \"$_shim_dir\" ]; then\n    if [ -z \"$_filtered\" ]; then _filtered=$_entry; else _filtered=\"$_filtered:$_entry\"; fi\n  fi\ndone\nIFS=$_ifs\nPATH=$_filtered\nexport PATH\nunset _shim_dir _ifs _filtered _entry\n");
    for key in [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
    ] {
        match env::var_os(key) {
            Some(value) => {
                let value = value
                    .to_str()
                    .with_context(|| format!("{key} must be UTF-8 to build a tool shim"))?;
                script.push_str(&format!("export {key}={}\n", quote(value)));
            }
            None => script.push_str(&format!("unset {key}\n")),
        }
    }
    script.push_str(&format!("exec {} \"$@\"\n", quote(tool)));
    Ok(script)
}

pub(crate) fn launch(command: &mut Command) -> Result<i32> {
    let status = command.status()?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        Ok(status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(1)))
    }
    #[cfg(not(unix))]
    {
        Ok(status.code().unwrap_or(1))
    }
}
