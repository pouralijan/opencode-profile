use crate::output::{print_output, print_table};
use crate::process::{child_command, launch, ChildPurpose};
use crate::profile::{Profile, Roots};
use crate::service;
use anyhow::{bail, Context, Result};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

const DEFAULT_COLLECTION: &str = "mattpocock";
const RTK_SKILL: &str = include_str!("skills/rtk/SKILL.md");
const USAGE: &str = "Use skills PROFILE, skills PROFILE show, or skills PROFILE install|uninstall|update COLLECTION";

fn check_directory(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => bail!("Refusing unsafe skills directory: {}", path.display()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err.into()),
    }
}

fn check_profile(profile: &Profile) -> Result<()> {
    profile.require_config()?;
    check_directory(&profile.config.join("skills"))?;
    Ok(())
}

fn marker(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => bail!("Refusing unsafe skills marker: {}", path.display()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err.into()),
    }
}

fn collection_parts(collection: &str) -> Result<Vec<String>> {
    let parts: Vec<String> = collection.split('/').map(str::to_string).collect();
    if parts.is_empty() || parts.len() > 2 {
        bail!("Invalid skills collection '{collection}'; use OWNER or OWNER/REPO");
    }
    for part in &parts {
        if part.is_empty()
            || part.starts_with('.')
            || !part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            bail!("Invalid skills collection '{collection}'; use OWNER or OWNER/REPO");
        }
    }
    Ok(parts)
}

fn collection_source(parts: &[String]) -> String {
    if parts.len() == 1 {
        format!("{}/skills", parts[0])
    } else {
        parts.join("/")
    }
}

fn collection_dest(profile: &Profile, parts: &[String]) -> Result<PathBuf> {
    let root = profile.config.join("skills");
    let mut dest = root;
    for (index, part) in parts.iter().enumerate() {
        dest.push(part);
        if index + 1 < parts.len() {
            check_directory(&dest)?;
        }
    }
    Ok(dest)
}

fn inspect_owner(dest: &Path) -> Result<(bool, Vec<OsString>)> {
    let mut children = Vec::new();
    let mut unmanaged = false;
    for entry in fs::read_dir(dest)? {
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_dir()
            && name
                .to_str()
                .is_some_and(|name| collection_parts(name).is_ok_and(|parts| parts.len() == 1))
            && marker(&entry.path().join(".managed"))?
        {
            children.push(name);
        } else if name != ".collections" {
            unmanaged = true;
        }
    }
    Ok((unmanaged, children))
}

fn ownership(dest: &Path, is_owner: bool) -> Result<(bool, Vec<OsString>)> {
    if !check_directory(dest)? {
        return Ok((false, Vec::new()));
    }
    let managed = marker(&dest.join(".managed"))?;
    let container = is_owner && marker(&dest.join(".collections"))?;
    let (unmanaged, children) = if is_owner {
        inspect_owner(dest)?
    } else {
        (false, Vec::new())
    };
    // Older installs only marked the child, so adopt a parent made solely of managed children.
    if !managed && (!is_owner || unmanaged || (children.is_empty() && !container)) {
        bail!("Refusing unmanaged skills directory: {}", dest.display());
    }
    Ok((managed, children))
}

pub(crate) fn list(profile: &Profile) -> Result<()> {
    let _lock = service::lock(profile)?;
    check_profile(profile)?;
    let root = profile.config.join("skills");
    let mut skills = Vec::new();
    if check_directory(&root)? {
        collect_skills(&root, &root, &mut skills)?;
    }
    skills.sort();
    if skills.is_empty() {
        print_output("No skills installed.");
    } else {
        print_output(&skills.join("\n"));
    }
    Ok(())
}

fn catalog(profile: &Profile) -> Result<()> {
    let _lock = service::lock(profile)?;
    check_profile(profile)?;
    let root = profile.config.join("skills");
    let mut rows = Vec::new();
    for (id, name) in [(DEFAULT_COLLECTION, DEFAULT_COLLECTION), ("rtk", "RTK")] {
        let dest = root.join(id);
        let status = if check_directory(&dest)? && marker(&dest.join(".managed"))? {
            "✓ installed"
        } else {
            "○ not installed"
        };
        rows.push([name.into(), status.into()]);
    }
    print_table(["Supported skill", "Status"], rows);
    print_output(&format!(
        "Install:   opencode-profile skills {} install <skill>\nUninstall: opencode-profile skills {} uninstall <skill>",
        profile.name, profile.name,
    ));
    Ok(())
}

fn collect_skills(root: &Path, dir: &Path, skills: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_skills(root, &entry.path(), skills)?;
        } else if kind.is_file() && entry.file_name() == "SKILL.md" {
            skills.push(dir.strip_prefix(root)?.display().to_string());
        }
    }
    Ok(())
}

fn stage_external(profile: &Profile, home: &Path, source: &str) -> Result<PathBuf> {
    // OpenCode discovers profile skills at $OPENCODE_CONFIG_DIR/skills, but the
    // official installer writes OpenCode's global target to $HOME/.agents/skills.
    fs::create_dir(home)?;
    let mut command = child_command(profile, "npx", ChildPurpose::SkillsInstaller)?;
    command
        .args([
            "-y",
            "skills@latest",
            "add",
            source,
            "-a",
            "opencode",
            "-g",
            "-y",
        ])
        .env("HOME", home)
        .env("npm_config_cache", profile.cache.join("npm"));
    let code =
        launch(&mut command).context("Failed to run npx; install Node.js to install skills")?;
    if code != 0 {
        bail!("Skill installer exited with status {code}");
    }
    let staging = home.join(".agents/skills");
    if !check_directory(home)?
        || !check_directory(&home.join(".agents"))?
        || !check_directory(&staging)?
    {
        bail!(
            "Skill installer did not create {}; check that OpenCode is a supported installer target",
            staging.display()
        );
    }
    let mut skills = Vec::new();
    collect_skills(&staging, &staging, &mut skills)?;
    if skills.is_empty() {
        bail!("Skill installer did not produce any skills");
    }
    Ok(staging)
}

fn replace(dest: &Path, next: &Path, backup: &Path, children: &[OsString]) -> Result<()> {
    for child in children {
        match fs::symlink_metadata(next.join(child)) {
            Ok(_) => bail!(
                "Skill conflicts with installed collection: {}",
                dest.join(child).display()
            ),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
    }
    if !check_directory(dest)? {
        fs::rename(next, dest)?;
        return Ok(());
    }
    fs::rename(dest, backup)?;
    let mut moved = 0;
    let result = (|| {
        for child in children {
            fs::rename(backup.join(child), next.join(child))?;
            moved += 1;
        }
        fs::rename(next, dest)
    })();
    if let Err(err) = result {
        let restore = (|| {
            for child in &children[..moved] {
                fs::rename(next.join(child), backup.join(child))?;
            }
            fs::rename(backup, dest)
        })();
        restore.with_context(|| {
            format!(
                "Could not restore skills after {err}; recover from {}",
                backup.parent().unwrap().display()
            )
        })?;
        return Err(err.into());
    }
    fs::remove_dir_all(backup)?;
    Ok(())
}

fn change(profile: &Profile, collection: &str, remove: bool) -> Result<()> {
    // Keep profile deletion and other skills commands out of the stage/publish transaction.
    let _lock = service::lock(profile)?;
    check_profile(profile)?;
    let parts = collection_parts(collection)?;
    let is_owner = parts.len() == 1;
    let dest = collection_dest(profile, &parts)?;
    let (managed, children) = ownership(&dest, is_owner)?;
    let parent = dest.parent().unwrap();
    if remove && !managed {
        print_output("No managed skills installed.");
        return Ok(());
    }
    if remove && children.is_empty() {
        let prune = !is_owner
            && marker(&parent.join(".collections"))?
            && !marker(&parent.join(".managed"))?
            && fs::read_dir(parent)?.count() == 2;
        fs::remove_dir_all(&dest)?;
        if prune {
            fs::remove_file(parent.join(".collections"))?;
            fs::remove_dir(parent)?;
        }
    } else {
        let staging = profile
            .config
            .join(format!(".skills-{}.tmp", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(&staging)?;
        let backup = staging.join("previous");
        let result = (|| {
            let next = if remove || collection == "rtk" {
                let next = staging.join("new");
                fs::create_dir(&next)?;
                if !remove {
                    // OpenCode stops discovery at a directory containing SKILL.md.
                    let skill = next.join("rtk");
                    fs::create_dir(&skill)?;
                    fs::write(skill.join("SKILL.md"), RTK_SKILL)?;
                }
                next
            } else {
                stage_external(profile, &staging.join("home"), &collection_source(&parts))?
            };
            if !remove && is_owner {
                let (_, children) = inspect_owner(&next)?;
                if !children.is_empty() || marker(&next.join(".collections"))? {
                    bail!("Installer output contains reserved skills markers");
                }
            }
            let marker = next.join(if remove { ".collections" } else { ".managed" });
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(marker)?;
            fs::create_dir_all(profile.config.join("skills"))?;
            if !is_owner && !check_directory(parent)? {
                fs::create_dir(parent)?;
                fs::write(parent.join(".collections"), "")?;
            }
            replace(&dest, &next, &backup, &children)
        })();
        // A failed rollback leaves both parts intact for manual recovery.
        if !backup.exists() {
            let _ = fs::remove_dir_all(&staging);
        }
        result?;
    }
    let action = if remove {
        "removed from"
    } else {
        "installed in"
    };
    print_output(&format!("✓ Skills {action} {}", dest.display()));
    Ok(())
}

fn is_action(value: &str) -> bool {
    matches!(value, "install" | "uninstall" | "update" | "show" | "list")
}

pub(crate) fn command(roots: &Roots, args: &[String]) -> Result<()> {
    let (profile_name, action, rest) = match args {
        [profile] => return catalog(&roots.profile(profile)?),
        [first, second, rest @ ..] if is_action(second) => (first.as_str(), second.as_str(), rest),
        // Also accept `skills ACTION PROFILE`.
        [first, second, rest @ ..] if is_action(first) => (second.as_str(), first.as_str(), rest),
        _ => bail!("{USAGE}"),
    };
    let profile = roots.profile(profile_name)?;
    if matches!(action, "show" | "list") {
        if !rest.is_empty() {
            bail!("skills {action} takes only a profile name");
        }
        return list(&profile);
    }
    if matches!(action, "install" | "uninstall") && rest.len() != 1 {
        bail!("Use skills PROFILE {action} COLLECTION");
    } else if rest.len() > 1 {
        bail!("Use skills PROFILE {action} [COLLECTION]");
    }
    let collection = rest
        .first()
        .map(String::as_str)
        .unwrap_or(DEFAULT_COLLECTION);
    let collection = match collection {
        value if value.eq_ignore_ascii_case("rtk") || value == "https://github.com/rtk-ai/rtk" => {
            "rtk"
        }
        other => other,
    };
    change(&profile, collection, action == "uninstall")
}
