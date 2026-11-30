use crate::{profile::Roots, service};
use std::process::{Command, Stdio};

const UNAVAILABLE: &str = "unavailable";

fn parse(bytes: &[u8]) -> Option<Vec<[String; 3]>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let mut entries = Vec::new();
    for integration in value.as_array()? {
        let id = integration.get("id")?.as_str()?;
        integration.get("name")?.as_str()?;
        if id.is_empty()
            || id.len() >= 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
        {
            return None;
        }
        for connection in integration.get("connections")?.as_array()? {
            let method = match connection.get("type")?.as_str()? {
                "credential" => {
                    connection.get("id")?.as_str()?;
                    connection.get("label")?.as_str()?;
                    match connection.get("method")?.as_str()? {
                        "key" => "key",
                        "oauth" => "oauth",
                        "external" => "external",
                        _ => return None,
                    }
                }
                "env" => {
                    connection.get("name")?.as_str()?;
                    "environment"
                }
                _ => return None,
            };
            let state = match connection.get("status") {
                Some(status) => {
                    if status.get("status")?.as_str()? != "needs_auth" {
                        return None;
                    }
                    status.get("message")?.as_str()?;
                    if let Some(url) = status.get("url") {
                        url.as_str()?;
                    }
                    "needs re-auth"
                }
                None => "configured",
            };
            entries.push([id.to_string(), method.to_string(), state.to_string()]);
        }
    }
    Some(entries)
}

pub(crate) fn overview(roots: &Roots) {
    // Never propagate child or lifecycle error chains into the credential-free view.
    match roots.names() {
        Ok(mut names) => {
            names.sort();
            for name in names {
                let result = roots
                    .profile(&name)
                    .and_then(|profile| service::prepare_client(&profile));
                let authentication = match result {
                    Ok((mut command, url)) => {
                        query(command.args(["auth", "list", "--server", &url, "--format", "json"]))
                    }
                    Err(_) => Err(()),
                };
                print_scope(&format!("Profile {name}"), authentication);
            }
        }
        Err(_) => print_scope("Profiles", Err(())),
    }
    print_scope(
        "OpenCode default/invoking environment",
        query(Command::new("opencode").args(["auth", "list", "--format", "json"])),
    );
    for scope in ["Desktop local/default", "Desktop selected server"] {
        print_scope(scope, Err(()));
    }
}

fn query(command: &mut Command) -> Result<Vec<[String; 3]>, ()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| parse(&output.stdout))
        .ok_or(())
}

fn print_scope(scope: &str, result: Result<Vec<[String; 3]>, ()>) {
    println!("{scope}");
    let rows = match result {
        Ok(rows) if rows.is_empty() => vec![["—".into(), "—".into(), "none configured".into()]],
        Ok(rows) => rows,
        Err(()) => vec![["—".into(), "—".into(), UNAVAILABLE.into()]],
    };
    crate::output::print_table_three(["Provider", "Method", "Status"], rows);
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn auth_schema_is_strict_and_credential_free() {
        let valid = br#"[{"id":"provider/test","name":"SECRET","connections":[{"type":"credential","id":"SECRET","label":"SECRET","method":"oauth","status":{"status":"needs_auth","message":"SECRET","url":"SECRET"}},{"type":"env","name":"SECRET"}],"token":"SECRET"}]"#;
        assert_eq!(
            parse(valid).unwrap(),
            vec![
                [
                    "provider/test".to_string(),
                    "oauth".to_string(),
                    "needs re-auth".to_string()
                ],
                [
                    "provider/test".to_string(),
                    "environment".to_string(),
                    "configured".to_string()
                ]
            ]
        );
        assert!(parse(b"[]").unwrap().is_empty());
        for invalid in [
            "{}",
            r#"[{"id":"bad\nid","name":"","connections":[]}]"#,
            r#"[{"id":"ok","name":"","connections":[{"type":"env","name":"","status":null}]}]"#,
            r#"[{"id":"ok","name":"","connections":[{"type":"env","name":"","status":{"status":"unknown","message":""}}]}]"#,
            r#"[{"id":"ok","name":"","connections":[{"type":"credential","id":"","label":"","method":"unknown"}]}]"#,
            r#"[{"id":"ok","name":"","connections":[{"type":"unknown"}]}]"#,
        ] {
            assert!(parse(invalid.as_bytes()).is_none(), "{invalid}");
        }
    }
}
