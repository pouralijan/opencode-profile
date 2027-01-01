use crate::profile::Profile;
use anyhow::{bail, Context, Result};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) enum Root {
    Config,
    Data,
    State,
    Cache,
}

impl Root {
    fn resolve(self, profile: &Profile) -> (&'static str, &Path) {
        match self {
            Self::Config => ("config", &profile.config),
            Self::Data => ("data", &profile.data),
            Self::State => ("state", &profile.state),
            Self::Cache => ("cache", &profile.cache),
        }
    }
}

pub(super) fn list(profile: &Profile) -> Result<Vec<(&'static str, String, u64)>> {
    let mut entries = Vec::new();
    for kind in [Root::Config, Root::Data, Root::State, Root::Cache] {
        let (label, root) = kind.resolve(profile);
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
    Ok(entries)
}

pub(super) fn clean<'a>(
    profile: &Profile,
    selections: &[(Root, &'a [String])],
    yes: bool,
) -> Result<Vec<(&'static str, &'a str)>> {
    let mut targets = Vec::new();
    for (kind, apps) in selections {
        if apps.is_empty() {
            continue;
        }
        let (label, root) = kind.resolve(profile);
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
                Ok(_) => targets.push((label, app.as_str(), path)),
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
    if yes {
        for (_, _, path) in &targets {
            remove_tree(path).with_context(|| {
                format!(
                    "Removing {}. If a tool uses subordinate UIDs (for example rootless Podman containers), run its reset command (for example `podman system reset --force` inside the profile environment) before cleaning",
                    path.display()
                )
            })?;
        }
    }
    Ok(targets
        .into_iter()
        .map(|(label, app, _)| (label, app))
        .collect())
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
