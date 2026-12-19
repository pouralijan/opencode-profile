use crate::output::print_output;
use crate::process::{launch, profile_command};
use crate::profile::{Profile, Roots};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_COLLECTION: &str = "mattpocock";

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

fn check_managed(dest: &Path) -> Result<bool> {
    if !check_directory(dest)? {
        return Ok(false);
    }
    if !fs::symlink_metadata(dest.join(".managed"))
        .map(|meta| meta.is_file())
        .unwrap_or(false)
    {
        bail!("Refusing unmanaged skills directory: {}", dest.display());
    }
    Ok(true)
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

pub(crate) fn remove(profile: &Profile, collection: &str) -> Result<()> {
    check_profile(profile)?;
    let parts = collection_parts(collection)?;
    let dest = collection_dest(profile, &parts)?;
    if check_managed(&dest)? {
        fs::remove_dir_all(&dest)?;
        print_output(&format!("✓ Skills removed from {}", dest.display()));
    } else {
        print_output("No managed skills installed.");
    }
    Ok(())
}

pub(crate) fn list(profile: &Profile) -> Result<()> {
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

pub(crate) fn install(profile: &Profile, collection: &str) -> Result<()> {
    check_profile(profile)?;
    let parts = collection_parts(collection)?;
    let source = collection_source(&parts);
    // OpenCode discovers profile skills at $OPENCODE_CONFIG_DIR/skills, but the
    // official installer writes OpenCode's global target to $HOME/.agents/skills.
    // Point the installer's HOME at the profile, then move its output into place.
    let dest = collection_dest(profile, &parts)?;
    check_managed(&dest)?;
    check_directory(&profile.config.join(".agents"))?;
    let staging = profile.config.join(".agents/skills");
    let _ = fs::remove_dir_all(&staging);
    let npm_cache = profile.config.join(".npm");
    let npm_cache_existed = npm_cache.exists();
    let mut command = profile_command(profile, "npx")?;
    command
        .args([
            "-y",
            "skills@latest",
            "add",
            &source,
            "-a",
            "opencode",
            "-g",
            "-y",
        ])
        .env("HOME", &profile.config)
        .env("npm_config_cache", profile.cache.join("npm"));
    let code =
        launch(&mut command).context("Failed to run npx; install Node.js to install skills")?;
    // npx keeps its own cache under the temporary HOME, not npm_config_cache.
    if !npm_cache_existed {
        let _ = fs::remove_dir_all(&npm_cache);
    }
    if code != 0 {
        bail!("Skill installer exited with status {code}");
    }
    if !staging.is_dir() {
        bail!(
            "Skill installer did not create {}; check that OpenCode is a supported installer target",
            staging.display()
        );
    }
    fs::write(staging.join(".managed"), "")?;
    fs::create_dir_all(profile.config.join("skills"))?;
    if check_managed(&dest)? {
        fs::remove_dir_all(&dest)?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(&staging, &dest)?;
    let _ = fs::remove_dir(profile.config.join(".agents"));
    print_output(&format!("✓ Skills installed in {}", dest.display()));
    Ok(())
}

fn is_action(value: &str) -> bool {
    matches!(value, "add" | "update" | "remove" | "show" | "list")
}

pub(crate) fn command(roots: &Roots, args: &[String]) -> Result<()> {
    let (profile_name, action, rest) = match args {
        [] => bail!("Use skills PROFILE show|add|remove|update [COLLECTION]"),
        [profile] => (profile.as_str(), "add", &[][..]),
        [first, second, rest @ ..] if is_action(second) => (first.as_str(), second.as_str(), rest),
        // Keep the older `skills add|remove|list|update PROFILE` syntax working.
        [first, second, rest @ ..] if is_action(first) => (second.as_str(), first.as_str(), rest),
        _ => bail!("Use skills PROFILE show|add|remove|update [COLLECTION]"),
    };
    let profile = roots.profile(profile_name)?;
    if matches!(action, "show" | "list") {
        if !rest.is_empty() {
            bail!("skills {action} takes only a profile name");
        }
        return list(&profile);
    }
    if rest.len() > 1 {
        bail!("Use skills PROFILE {action} [COLLECTION]");
    }
    let collection = rest
        .first()
        .map(String::as_str)
        .unwrap_or(DEFAULT_COLLECTION);
    if action == "remove" {
        remove(&profile, collection)
    } else {
        install(&profile, collection)
    }
}
