use crate::{profile::Profile, service};
use anyhow::{bail, Context, Result};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::Path,
};

fn valid_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    if !matches!(bytes.next(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
        || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return false;
    }
    let key = key.to_ascii_uppercase();
    !matches!(
        key.as_str(),
        "HOME"
            | "PATH"
            | "XDG_CONFIG_HOME"
            | "XDG_DATA_HOME"
            | "XDG_STATE_HOME"
            | "XDG_CACHE_HOME"
            | "OPENCODE_CONFIG_DIR"
            | "OPENCODE_PROFILE"
            | "OPENCODE_PASSWORD"
            | "OPENCODE_SERVER"
            | "OPENCODE_SERVICE"
    ) && !key.starts_with("OPENCODE_SERVER_")
        && !key.starts_with("OPENCODE_SERVICE_")
}

fn parse_line(line: &str) -> Option<Option<(&str, String)>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Some(None);
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    if !valid_key(key) {
        return None;
    }
    let value = value.trim();
    let value: String = if value.starts_with('"') {
        serde_json::from_str(value).ok()?
    } else if let Some(value) = value.strip_prefix('\'') {
        let value = value.strip_suffix('\'')?;
        if value.contains('\'') {
            return None;
        }
        value.to_owned()
    } else {
        value.to_owned()
    };
    (!value.contains('\0')).then_some(Some((key, value)))
}

fn lines(text: &str) -> impl Iterator<Item = Result<(&str, Option<(&str, String)>)>> {
    text.split_inclusive('\n').enumerate().map(|(i, line)| {
        parse_line(line)
            .map(|entry| (line, entry))
            .with_context(|| format!("Invalid profile .env entry on line {}", i + 1))
    })
}

fn require_private_file(metadata: &Metadata) -> Result<()> {
    if !metadata.is_file() {
        bail!("Profile .env must be a regular file, not a symlink");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            bail!("Profile .env must have owner-only permissions; use chmod 600");
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(String::new()),
        Err(err) => return Err(err).context("Cannot inspect profile .env"),
    };
    require_private_file(&metadata)?;
    let mut file = File::open(path).context("Cannot open profile .env")?;
    let opened = file.metadata()?;
    require_private_file(&opened)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (opened.dev(), opened.ino()) != (metadata.dev(), metadata.ino()) {
            bail!("Profile .env changed while opening; retry");
        }
    }
    let mut text = String::new();
    file.read_to_string(&mut text)
        .context("Cannot read profile .env as UTF-8")?;
    Ok(text)
}

pub(crate) fn load(profile: &Profile) -> Result<BTreeMap<String, String>> {
    profile.require_config()?;
    let text = read(&profile.config.join(".env"))?;
    let mut entries = BTreeMap::new();
    for line in lines(&text) {
        if let (_, Some((key, value))) = line? {
            entries.insert(key.to_owned(), value);
        }
    }
    Ok(entries)
}

pub(crate) fn set(profile: &Profile, key: &str, value: &str) -> Result<()> {
    if value.contains('\0') {
        bail!("Profile environment values cannot contain NUL");
    }
    update(profile, key, Some(value)).map(|_| ())
}

pub(crate) fn remove(profile: &Profile, key: &str) -> Result<bool> {
    update(profile, key, None)
}

fn update(profile: &Profile, key: &str, value: Option<&str>) -> Result<bool> {
    if !valid_key(key) {
        bail!("Invalid or reserved profile environment name");
    }
    let _lock = service::lock(profile)?;
    profile.require_config()?;
    let path = profile.config.join(".env");
    let text = read(&path)?;
    let mut output = String::new();
    let mut found = false;
    for line in lines(&text) {
        let (raw, entry) = line?;
        if entry.is_some_and(|(name, _)| name == key) {
            found = true;
        } else {
            output.push_str(raw);
        }
    }
    if let Some(value) = value {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&format!("{key}={}\n", serde_json::to_string(value)?));
    }
    if found || value.is_some() {
        write(&path, &output)?;
    }
    Ok(found)
}

fn write(path: &Path, text: &str) -> Result<()> {
    let temp = path.with_file_name(format!(".env-{}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp).context("Cannot create private .env")?;
    let result = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotenv_literals_and_redacted_errors() {
        let value = " unicode: 猫, newline:\n, quote:\", backslash:\\ ";
        let encoded = format!("KEY={}", serde_json::to_string(value).unwrap());
        assert_eq!(parse_line(&encoded), Some(Some(("KEY", value.into()))));
        assert_eq!(
            parse_line("KEY = '  $HOME # literal  '\r\n"),
            Some(Some(("KEY", "  $HOME # literal  ".into())))
        );
        assert_eq!(
            parse_line("KEY = foo=bar "),
            Some(Some(("KEY", "foo=bar".into())))
        );
        for invalid in [
            "KEY=\"not-secret",
            "KEY=\"\\u0000\"",
            "1KEY=not-secret",
            "opencode_service_extra=not-secret",
        ] {
            let text = format!("# comment\r\n{invalid}");
            assert_eq!(
                lines(&text).nth(1).unwrap().unwrap_err().to_string(),
                "Invalid profile .env entry on line 2"
            );
        }
    }
}
