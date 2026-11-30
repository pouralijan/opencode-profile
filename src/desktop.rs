//! Version-pinned private Desktop store updates. Never inspect the shared store.
use crate::profile::Profile;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(crate) fn verify() -> Result<PathBuf> {
    if !cfg!(target_os = "linux") {
        bail!("Experimental auto-add supports Linux Desktop 2.4.2 only; use desktop NAME --manual");
    }
    let executable = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|p| p.join("opencode-desktop"))
        .find(|p| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                p.is_file()
            }
        })
        .context("Install Linux Desktop 2.4.2 or use desktop NAME --manual")?;
    let executable = fs::canonicalize(executable)?;
    let metadata = fs::metadata(&executable)?;
    if metadata.len() > 4096 {
        bail!("Unsupported Desktop launcher layout; use desktop NAME --manual");
    }
    let wrapper = fs::read_to_string(&executable)
        .context("Unsupported Desktop launcher layout; use desktop NAME --manual")?;
    let lines: Vec<_> = wrapper.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() != 2 || !matches!(lines[0], "#!/usr/bin/sh" | "#!/bin/sh") {
        bail!("Unsupported Desktop launcher layout; use desktop NAME --manual");
    }
    let words: Vec<_> = lines[1].split_whitespace().collect();
    if words.len() != 4
        || words[0] != "exec"
        || words[1] != "electron44"
        || words[3] != "\"$@\""
        || !words[2].starts_with('/')
        || !words[2].ends_with("/app.asar")
        || !words[2]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    {
        bail!("Unsupported Desktop launcher layout; use desktop NAME --manual");
    }
    let package = package(Path::new(words[2]))
        .context("Cannot verify Desktop archive; use desktop NAME --manual")?;
    if package.get("version").and_then(Value::as_str) != Some("2.4.2") {
        bail!("Experimental auto-add requires Desktop 2.4.2; use desktop NAME --manual");
    }
    Ok(executable)
}

fn package(path: &Path) -> Result<Value> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut prefix = [0u8; 16];
    file.read_exact(&mut prefix)?;
    let number = |start| u32::from_le_bytes(prefix[start..start + 4].try_into().unwrap()) as u64;
    let header = number(4);
    let json_len = number(12);
    if number(0) != 4
        || header < 8
        || header > 16 * 1024 * 1024
        || number(8) + 4 != header
        || json_len > header - 8
        || header - 8 - json_len > 3
        || 8 + header > length
    {
        bail!("Invalid ASAR header");
    }
    let mut bytes = vec![0; json_len as usize];
    file.read_exact(&mut bytes)?;
    let index: Value = serde_json::from_slice(&bytes)?;
    let entry = &index["files"]["package.json"];
    let size = entry["size"].as_u64().context("Missing package size")?;
    let offset = entry["offset"]
        .as_str()
        .context("Missing package offset")?
        .parse::<u64>()?;
    if entry.get("unpacked").is_some() || entry.get("link").is_some() || size > 1024 * 1024 {
        bail!("Unsupported ASAR package entry");
    }
    let start = (8 + header)
        .checked_add(offset)
        .context("ASAR offset overflow")?;
    if start.checked_add(size).is_none_or(|end| end > length) {
        bail!("ASAR package outside archive");
    }
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = vec![0; size as usize];
    file.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub(crate) fn fresh(profile: &Profile) -> Result<PathBuf> {
    let path = profile.config.join(".xdg/ai.opencode.desktop");
    for ancestor in path.parent().context("Missing Desktop parent")?.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                bail!("Unsafe Desktop parent: {}", ancestor.display())
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    match fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => bail!("Unsafe Desktop store"),
        Ok(_) => validate(&path)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(path)
}

pub(crate) fn seed(path: &Path, url: &str, password: &str) -> Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    fs::create_dir_all(path.parent().context("Missing Desktop parent")?)?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    if path.exists() {
        validate(path)?;
        if path.join("drafts.sqlite").exists() {
            return update_database(path, url, password);
        }
        if path.join("opencode.global.dat").exists() {
            return update_legacy(path, url, password);
        }
    } else {
        builder.create(path)?;
    }
    let mut created_file = false;
    let result = (|| -> Result<()> {
        let state = json!({"list":[{"type":"http","http":{"url":url,"password":password}}],
            "hidden":{"sidecar":true},"lastProjectID":{},"usedProjectIDs":{},"hostnames":{},"projects":{}});
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(path.join("opencode.global.dat"))?;
        created_file = true;
        #[cfg(unix)]
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&serde_json::to_vec(
            &json!({"server":serde_json::to_string(&state)?}),
        )?)?;
        file.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        if created_file {
            let _ = fs::remove_file(path.join("opencode.global.dat"));
        }
        let _ = fs::remove_dir(path);
    }
    result
}

fn safe_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() || !m.is_file() => bail!("Unsafe Desktop store file"),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[cfg(not(unix))]
fn validate(_: &Path) -> Result<()> {
    bail!("Experimental auto-add supports Linux Desktop 2.4.2 only")
}

#[cfg(unix)]
fn validate(path: &Path) -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        bail!("Desktop store must be a private 0700 directory");
    }
    for name in ["SingletonLock", "SingletonSocket", "SingletonCookie"] {
        match fs::symlink_metadata(path.join(name)) {
            Ok(_) => bail!("Close Desktop before experimental auto-add; never remove its lock markers automatically"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    let db = safe_file(&path.join("drafts.sqlite"))?;
    let legacy = safe_file(&path.join("opencode.global.dat"))?;
    for name in [
        "drafts.sqlite-wal",
        "drafts.sqlite-shm",
        "drafts.sqlite-journal",
    ] {
        safe_file(&path.join(name))?;
    }
    if db && legacy {
        bail!("Ambiguous Desktop database and legacy seed; refusing auto-add");
    }
    if db {
        let status = Command::new("sqlite3")
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context("Existing Desktop databases require sqlite3 on PATH")?;
        if !status.success() {
            bail!("Existing Desktop databases require a working sqlite3 on PATH");
        }
    }
    if !db && !legacy && fs::read_dir(path)?.next().is_some() {
        bail!("Unknown Desktop store format");
    }
    if metadata.permissions().mode() & 0o7777 != 0o700 {
        // Operate on the validated inode, never a replacement symlink target.
        let directory = File::open(path).context("Cannot open private Desktop directory")?;
        let opened = directory.metadata()?;
        if !opened.is_dir() || opened.dev() != metadata.dev() || opened.ino() != metadata.ino() {
            bail!("Desktop store changed during validation");
        }
        directory
            .set_permissions(fs::Permissions::from_mode(0o700))
            .context("Cannot make profile-private Desktop directory 0700; use desktop NAME --manual or fix filesystem permissions")?;
    }
    Ok(())
}

fn merge(mut state: Value, url: &str, password: &str) -> Result<Value> {
    let list = state
        .as_object_mut()
        .and_then(|s| s.get_mut("list"))
        .and_then(Value::as_array_mut)
        .context("Malformed Desktop server state")?;
    let mut found = false;
    for entry in list.iter_mut() {
        if entry.get("type").and_then(Value::as_str) == Some("http")
            && entry.pointer("/http/url").and_then(Value::as_str) == Some(url)
        {
            let http = entry["http"]
                .as_object_mut()
                .context("Malformed Desktop HTTP server")?;
            http.insert("password".into(), json!(password));
            http.remove("authToken");
            entry
                .as_object_mut()
                .context("Malformed Desktop server")?
                .remove("authToken");
            found = true;
        }
    }
    if !found {
        list.push(json!({"type":"http","http":{"url":url,"password":password}}));
    }
    // Desktop 2.4.2 Z.key uses the HTTP URL verbatim (a branded string),
    // and the literal "sidecar" for its built-in server.
    let hidden = state
        .as_object_mut()
        .context("Malformed Desktop server state")?
        .entry("hidden")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("Malformed Desktop hidden server state")?;
    hidden.insert("sidecar".into(), json!(true));
    hidden.remove(url);
    Ok(state)
}

#[cfg(not(unix))]
fn private_new(_: &Path) -> Result<File> {
    bail!("Experimental auto-add supports Linux Desktop 2.4.2 only")
}

#[cfg(unix)]
fn private_new(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    Ok(OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?)
}

fn backup_path(path: &Path, name: &str) -> Result<PathBuf> {
    for index in 0..1000 {
        let candidate = path.join(format!("{name}.backup-{}-{index}", std::process::id()));
        match private_new(&candidate) {
            Ok(file) => {
                file.sync_all()?;
                return Ok(candidate);
            }
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) =>
            {
                ()
            }
            Err(e) => return Err(e),
        }
    }
    bail!("Cannot create private Desktop backup")
}

fn update_legacy(path: &Path, url: &str, password: &str) -> Result<()> {
    let target = path.join("opencode.global.dat");
    let mut bytes = Vec::new();
    File::open(&target)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 8 * 1024 * 1024 {
        bail!("Desktop seed too large");
    }
    let mut outer: Value =
        serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("Malformed Desktop seed"))?;
    let state = outer
        .get("server")
        .and_then(Value::as_str)
        .context("Malformed Desktop seed")?;
    let state = serde_json::from_str(state)
        .map_err(|_| anyhow::anyhow!("Malformed Desktop server state"))?;
    outer["server"] = json!(serde_json::to_string(&merge(state, url, password)?)?);
    let backup = backup_path(path, "opencode.global.dat")?;
    let mut file = OpenOptions::new().write(true).open(backup)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    let temporary = path.join("opencode.global.dat.update");
    let mut file = private_new(&temporary)?;
    file.write_all(&serde_json::to_vec(&outer)?)?;
    file.sync_all()?;
    validate(path)?;
    fs::rename(temporary, target)?;
    Ok(())
}

#[cfg(not(unix))]
fn update_database(_: &Path, _: &str, _: &str) -> Result<()> {
    bail!("Experimental auto-add supports Linux Desktop 2.4.2 only")
}

#[cfg(unix)]
fn update_database(path: &Path, url: &str, password: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let target = path.join("drafts.sqlite");
    if fs::metadata(&target)?.permissions().mode() & 0o222 == 0 {
        bail!("Desktop database is read-only");
    }
    let mut child = Command::new("sqlite3")
        .arg("-batch")
        .arg("-bail")
        .arg(&target)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Existing Desktop databases require sqlite3 on PATH")?;
    let result = (|| -> Result<()> {
        let mut input = child.stdin.take().context("Cannot open SQLite input")?;
        let mut output = BufReader::new(child.stdout.take().context("Cannot open SQLite output")?);
        fn exchange(
            input: &mut impl Write,
            output: &mut impl BufRead,
            sql: &str,
        ) -> Result<String> {
            writeln!(input, "{sql}")?;
            input.flush()?;
            let mut line = String::new();
            output.take(16 * 1024 * 1024).read_line(&mut line)?;
            if !line.ends_with('\n') {
                bail!("Desktop SQLite operation failed");
            }
            Ok(line.trim_end().to_owned())
        }
        let schema = exchange(&mut input, &mut output,
            "BEGIN IMMEDIATE; SELECT json_group_array(json_array(name,type,\"notnull\",pk)) FROM pragma_table_info('state');")?;
        let mut schema: Value = serde_json::from_str(&schema)?;
        if let Some(columns) = schema.as_array_mut() {
            for column in columns {
                if let Some(kind) = column.get_mut(1) {
                    if let Some(spelling) = kind.as_str() {
                        *kind = Value::String(spelling.to_ascii_uppercase());
                    }
                }
            }
        }
        if schema
            != json!([
                ["name", "TEXT", 1, 1],
                ["key", "TEXT", 1, 2],
                ["value", "TEXT", 1, 0],
                ["updated_at", "INTEGER", 1, 0]
            ])
        {
            bail!("Unsupported Desktop database schema");
        }
        let raw = exchange(&mut input, &mut output,
            "SELECT json_quote((SELECT value FROM state WHERE name='opencode.global.dat' AND key='server'));")?;
        let raw: Option<String> = serde_json::from_str(&raw)?;
        let state = match raw {
            Some(raw) => serde_json::from_str(&raw)?,
            None => {
                json!({"list":[],"hidden":{},"lastProjectID":{},"usedProjectIDs":{},"hostnames":{},"projects":{}})
            }
        };
        let state = serde_json::to_string(&merge(state, url, password)?)?;
        let backup = backup_path(path, "drafts.sqlite")?;
        let backup =
            serde_json::to_string(backup.to_str().context("Non-UTF8 Desktop backup path")?)?;
        // SQLite's online backup includes committed WAL content, unlike a file copy.
        let mut copier = Command::new("sqlite3")
            .arg("-batch")
            .arg("-bail")
            .arg(&target)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut backup_input = copier.stdin.take().context("Cannot open backup input")?;
        writeln!(backup_input, ".backup {backup}")?;
        drop(backup_input);
        if !copier.wait()?.success() {
            bail!("Desktop SQLite backup failed");
        }
        validate(path)?;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let sql = format!("INSERT INTO state(name,key,value,updated_at) VALUES('opencode.global.dat','server','{}',{timestamp}) ON CONFLICT(name,key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at; COMMIT; SELECT 'done';", state.replace('\'', "''"));
        if exchange(&mut input, &mut output, &sql)? != "done" {
            bail!("Desktop SQLite update failed");
        }
        drop(input);
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result.map_err(|_| anyhow::anyhow!("Desktop database update failed; unsupported, malformed, locked or read-only store (backup, if created, is in the private store)"))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn experimental_hidden_map_validation_and_initialization() {
        let updated = merge(json!({"list":[],"extra":42}), "http://target", "new").unwrap();
        assert_eq!(updated["hidden"], json!({"sidecar":true}));
        assert_eq!(updated["extra"], 42);
        for hidden in [json!(null), json!([]), json!(true), json!("secret")] {
            assert!(merge(json!({"list":[],"hidden":hidden}), "http://target", "new").is_err());
        }
    }

    #[test]
    fn experimental_malformed_sqlite_is_unchanged_and_errors_are_private() {
        if Command::new("sqlite3").arg("-version").output().is_err() {
            eprintln!("Skipping SQLite fixture: sqlite3 is not installed");
            return;
        }
        for (updated_type, value) in [
            ("TEXT", r#"{"list":[],"secret":"SCHEMA-SECRET"}"#),
            ("INTEGER", r#"{"list": ["JSON-SECRET"], broken"#),
            ("INTEGER", r#"{"list":[],"hidden":null}"#),
            ("INTEGER", r#"{"list":[],"hidden":[]}"#),
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = dir.path().join("drafts.sqlite");
            let mut child = Command::new("sqlite3")
                .arg(&target)
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            writeln!(child.stdin.take().unwrap(),
                "CREATE TABLE state(name TEXT NOT NULL,key TEXT NOT NULL,value TEXT NOT NULL,updated_at {updated_type} NOT NULL,PRIMARY KEY(name,key)); INSERT INTO state VALUES('opencode.global.dat','server','{}',1);",
                value.replace('\'', "''")).unwrap();
            assert!(child.wait().unwrap().success());
            let before = fs::read(&target).unwrap();
            let error =
                update_database(dir.path(), "http://target", "PASSWORD-SECRET").unwrap_err();
            let error = format!("{error:#}");
            assert!(error.starts_with("Desktop database update failed;"));
            for secret in ["SCHEMA-SECRET", "JSON-SECRET", "PASSWORD-SECRET"] {
                assert!(!error.contains(secret));
            }
            assert_eq!(fs::read(&target).unwrap(), before);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn experimental_existing_sqlite_preserves_and_backs_up() {
        if Command::new("sqlite3").arg("-version").output().is_err() {
            eprintln!("Skipping SQLite fixture: sqlite3 is not installed");
            return;
        }
        let dir = tempfile::Builder::new()
            .prefix("desktop ' quoted ")
            .tempdir()
            .unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let target = dir.path().join("drafts.sqlite");
        let original = json!({"extra":42,"hidden":{"sidecar":false,"http://target":true,"http://other":true},"list":[
            {"type":"http","label":"keep","authToken":"entry-obsolete","http":{"url":"http://target","password":"old","authToken":"obsolete","extra":true}},
            {"type":"http","http":{"url":"http://other","password":"unrelated"}}
        ]});
        let mut child = Command::new("sqlite3")
            .arg(&target)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "PRAGMA journal_mode=WAL; CREATE TABLE state(name text NOT NULL,key text NOT NULL,value text NOT NULL,updated_at integer NOT NULL,PRIMARY KEY(name,key)); INSERT INTO state VALUES('opencode.global.dat','server','{}',1),('other','setting','keep',2);", original.to_string().replace('\'', "''")).unwrap();
        assert!(child.wait().unwrap().success());
        seed(dir.path(), "http://target", "new").unwrap();
        seed(dir.path(), "http://target", "rotated").unwrap();
        let query = |db: &Path, sql: &str| {
            let mut child = Command::new("sqlite3")
                .arg(db)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            writeln!(child.stdin.take().unwrap(), "{sql}").unwrap();
            String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
        };
        let updated: Value = serde_json::from_str(&query(
            &target,
            "SELECT value FROM state WHERE key='server';",
        ))
        .unwrap();
        let mut expected = original.clone();
        expected["hidden"] = json!({"sidecar":true,"http://other":true});
        expected["list"][0]["http"]["password"] = json!("rotated");
        expected["list"][0]["http"]
            .as_object_mut()
            .unwrap()
            .remove("authToken");
        expected["list"][0]
            .as_object_mut()
            .unwrap()
            .remove("authToken");
        assert_eq!(updated, expected);
        assert_eq!(
            query(&target, "SELECT value FROM state WHERE name='other';").trim(),
            "keep"
        );
        let backup = dir
            .path()
            .join(format!("drafts.sqlite.backup-{}-0", std::process::id()));
        assert_eq!(
            fs::metadata(&backup).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let saved: Value = serde_json::from_str(&query(
            &backup,
            "SELECT value FROM state WHERE key='server';",
        ))
        .unwrap();
        assert_eq!(saved, original);
        symlink("/nonexistent", dir.path().join("SingletonLock")).unwrap();
        assert!(validate(dir.path()).is_err());
    }
}
