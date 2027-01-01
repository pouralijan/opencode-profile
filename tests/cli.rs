use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

#[cfg(target_os = "linux")]
#[test]
fn experimental_desktop_fresh_seed_and_fail_closed() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let home = TempDir::new().unwrap();
    let home = home.path();
    let path = install_fake_opencode(home);
    let bin = home.join("bin");
    let archive = bin.join("app.asar");
    let write_archive = |version: &str| {
        let package = serde_json::to_vec(&serde_json::json!({"version":version})).unwrap();
        let index = serde_json::to_vec(&serde_json::json!({"files":{"package.json":{
            "size":package.len(),"offset":"0"
        }}}))
        .unwrap();
        let padded = (index.len() + 3) & !3;
        let mut bytes = Vec::new();
        for n in [
            4u32,
            (padded + 8) as u32,
            (padded + 4) as u32,
            index.len() as u32,
        ] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(index);
        bytes.resize(16 + padded, 0);
        bytes.extend(package);
        fs::write(&archive, bytes).unwrap();
    };
    let launcher = bin.join("opencode-desktop");
    fs::write(
        &launcher,
        format!("#!/bin/sh\nexec electron44 {} \"$@\"\n", archive.display()),
    )
    .unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();
    let electron = bin.join("electron44");
    fs::write(&electron, "#!/bin/sh\n[ -z \"${OPENCODE_PASSWORD:-}\" ] || exit 92\n[ -z \"${OPENCODE_SERVER_PASSWORD:-}\" ] || exit 93\nprintf launched > \"$HOME/desktop-$OPENCODE_PROFILE\"\nprintf CHILD-SECRET\n").unwrap();
    fs::set_permissions(&electron, fs::Permissions::from_mode(0o755)).unwrap();
    let run_path = |name: &str, search_path: &str| {
        Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
            .args(["desktop", name])
            .env("HOME", home)
            .env("PATH", search_path)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("OPENCODE_PASSWORD", "inherited-secret")
            .env("OPENCODE_SERVER_PASSWORD", "inherited-secret")
            .output()
            .unwrap()
    };
    let run = |name: &str| run_path(name, &path);
    for name in ["a", "b", "bad"] {
        assert!(invoke(home, &["create", name]).status.success());
    }
    write_archive("2.4.1");
    let unsupported = run("bad");
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("--manual"));
    assert!(!config(home, "bad").join("service.json").exists());
    fs::write(&archive, [0; 16]).unwrap();
    assert!(!run("bad").status.success());
    assert!(!config(home, "bad").join("service.json").exists());
    write_archive("2.4.2");
    let store = |name: &str| config(home, name).join(".xdg/ai.opencode.desktop");
    fs::create_dir_all(store("bad").parent().unwrap()).unwrap();
    symlink(home, store("bad")).unwrap();
    assert!(!run("bad").status.success());
    assert!(!config(home, "bad").join("service.json").exists());
    fs::remove_file(store("bad")).unwrap();
    fs::write(store("bad"), "do not read existing store").unwrap();
    assert!(!run("bad").status.success());
    fs::remove_file(store("bad")).unwrap();
    fs::create_dir(store("bad")).unwrap();
    fs::set_permissions(store("bad"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink(
        home.join("missing-lock"),
        store("bad").join("SingletonLock"),
    )
    .unwrap();
    assert!(!run("bad").status.success());
    assert!(!config(home, "bad").join("service.json").exists());
    assert_eq!(
        fs::metadata(store("bad")).unwrap().permissions().mode() & 0o777,
        0o755
    );
    fs::remove_file(store("bad").join("SingletonLock")).unwrap();
    let sentinel = home.join("outside");
    fs::write(&sentinel, "untouched").unwrap();
    fs::set_permissions(&sentinel, fs::Permissions::from_mode(0o644)).unwrap();
    for name in ["drafts.sqlite", "opencode.global.dat", "drafts.sqlite-wal"] {
        symlink(&sentinel, store("bad").join(name)).unwrap();
        assert!(!run("bad").status.success());
        assert_eq!(fs::read_to_string(&sentinel).unwrap(), "untouched");
        assert_eq!(
            fs::metadata(&sentinel).unwrap().permissions().mode() & 0o777,
            0o644
        );
        fs::remove_file(store("bad").join(name)).unwrap();
    }
    fs::remove_dir(store("bad")).unwrap();
    let xdg = config(home, "bad").join(".xdg");
    fs::remove_dir(&xdg).unwrap();
    symlink(home, &xdg).unwrap();
    assert!(!run("bad").status.success());
    assert!(!config(home, "bad").join("service.json").exists());
    fs::remove_file(&xdg).unwrap();
    fs::create_dir_all(store("bad")).unwrap();
    fs::set_permissions(store("bad"), fs::Permissions::from_mode(0o700)).unwrap();
    let db = store("bad").join("drafts.sqlite");
    fs::write(&db, "missing-sqlite-sentinel").unwrap();
    let missing_sqlite = run_path("bad", bin.to_str().unwrap());
    assert!(!missing_sqlite.status.success());
    assert!(String::from_utf8_lossy(&missing_sqlite.stderr).contains("sqlite3"));
    assert_eq!(fs::read_to_string(&db).unwrap(), "missing-sqlite-sentinel");
    assert!(!config(home, "bad").join("service.json").exists());
    fs::remove_file(db).unwrap();
    fs::remove_dir(store("bad")).unwrap();
    fs::create_dir_all(state(home, "bad")).unwrap();
    fs::write(state(home, "bad").join("fake-start-fail"), "").unwrap();
    assert!(!run("bad").status.success());
    assert!(!store("bad").exists());
    fs::create_dir_all(store("a")).unwrap();
    fs::set_permissions(store("a"), fs::Permissions::from_mode(0o755)).unwrap();
    for name in ["a", "b"] {
        let out = run(name);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(!stdout.contains("inherited-secret") && !stdout.contains("CHILD-SECRET"));
        let seed = store(name).join("opencode.global.dat");
        let outer: serde_json::Value = serde_json::from_slice(&fs::read(&seed).unwrap()).unwrap();
        let value: serde_json::Value =
            serde_json::from_str(outer["server"].as_str().unwrap()).unwrap();
        let record: serde_json::Value = serde_json::from_slice(
            &fs::read(state(home, name).join("opencode/service.json")).unwrap(),
        )
        .unwrap();
        assert!(!stdout.contains(record["password"].as_str().unwrap()));
        assert_eq!(
            value,
            serde_json::json!({"list":[{"type":"http","http":{"url":record["url"],"password":record["password"]}}],
            "hidden":{"sidecar":true},"lastProjectID":{},"usedProjectIDs":{},"hostnames":{},"projects":{}})
        );
        assert_eq!(
            fs::metadata(&seed).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(store(name)).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let mut outer = outer;
        outer["unrelated"] = serde_json::json!({"preserved":true});
        let mut legacy = value.clone();
        legacy["hidden"] = serde_json::json!({"sidecar":false,"unrelated":true});
        legacy["hidden"][record["url"].as_str().unwrap()] = serde_json::json!(true);
        outer["server"] = serde_json::json!(serde_json::to_string(&legacy).unwrap());
        fs::write(&seed, serde_json::to_vec(&outer).unwrap()).unwrap();
        assert!(run(name).status.success());
        let updated: serde_json::Value = serde_json::from_slice(&fs::read(&seed).unwrap()).unwrap();
        legacy["hidden"] = serde_json::json!({"sidecar":true,"unrelated":true});
        outer["server"] = serde_json::json!(serde_json::to_string(&legacy).unwrap());
        assert_eq!(updated, outer);
        assert!(fs::read_dir(store(name)).unwrap().any(|entry| entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("opencode.global.dat.backup-")));
    }
    // Wait only for the fake detached child, never for a real Desktop.
    for _ in 0..100 {
        if home.join("desktop-a").exists() && home.join("desktop-b").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(home.join("desktop-a").exists());
    assert!(home.join("desktop-b").exists());
    assert!(
        fake_command(home, &path, &["desktop", "a", "--experimental-auto-add"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!fake_command(
        home,
        &path,
        &["desktop", "a", "--manual", "--experimental-auto-add"]
    )
    .output()
    .unwrap()
    .status
    .success());
    fs::write(&launcher, "#!/bin/sh\nexit 0\n").unwrap();
    let unsupported = run("bad");
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("--manual"));
}

fn invoke(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .output()
        .unwrap()
}

fn config(home: &Path, name: &str) -> std::path::PathBuf {
    home.join("config/opencode-profile/profiles").join(name)
}

fn data(home: &Path, name: &str) -> std::path::PathBuf {
    home.join("data/opencode-profile/profiles").join(name)
}

#[cfg(unix)]
fn state(home: &Path, name: &str) -> std::path::PathBuf {
    home.join("state/opencode-profile/profiles").join(name)
}

#[cfg(unix)]
fn install_fake_opencode(home: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let executable = bin.join("opencode");
    fs::write(&executable, r##"#!/bin/sh
set -eu
record="$XDG_STATE_HOME/opencode/service.json"
if [ "${1:-}" = service ]; then
    mkdir -p "$XDG_STATE_HOME/opencode"
    printf '%s\n' "$*" >> "$XDG_STATE_HOME/fake-calls"
    case "$2" in
        start)
            [ ! -f "$XDG_STATE_HOME/fake-start-fail" ] || exit 19
            if [ ! -f "$record" ]; then
                count=0
                [ ! -f "$XDG_STATE_HOME/fake-starts" ] || read -r count < "$XDG_STATE_HOME/fake-starts"
                count=$((count + 1))
                printf '%s\n' "$count" > "$XDG_STATE_HOME/fake-starts"
                if [ -f "$HOME/observe-profile-env" ]; then
                    printf '%s' "${TEST_PROFILE_VALUE-}" > "$XDG_STATE_HOME/fake-start-env"
                fi
                port=49374
                if [ -f "$OPENCODE_CONFIG_DIR/service.json" ]; then
                    port=$(sed -n 's/.*"port":[[:space:]]*\([0-9][0-9]*\).*/\1/p' "$OPENCODE_CONFIG_DIR/service.json")
                fi
                printf '{"hostname":"127.0.0.1","port":%s,"password":"fake"}\n' "$port" > "$OPENCODE_CONFIG_DIR/service.json"
                printf '{"version":"2.1.3","pid":123,"id":"fake-%s","url":"http://127.0.0.1:%s","password":"fake"}\n' "$count" "$port" > "$record"
            fi
            ;;
        status)
            if [ -f "$HOME/observe-profile-env" ]; then
                printf '%s' "${TEST_PROFILE_VALUE-}" > "$XDG_STATE_HOME/fake-status-env"
            fi
            if [ -f "$record" ] && [ ! -f "$XDG_STATE_HOME/fake-stale" ]; then
                sed -n 's/.*"url":"\([^"]*\)".*/\1/p' "$record"
            else
                printf 'stopped\n'
            fi
            ;;
        stop)
            [ ! -f "$XDG_STATE_HOME/fake-stop-fail" ] || exit 17
            if [ -f "$HOME/observe-profile-env" ]; then
                printf '%s' "${TEST_PROFILE_VALUE-}" > "$XDG_STATE_HOME/fake-stop-env"
            fi
            rm -f "$record"
            ;;
        *) exit 2 ;;
    esac
    exit 0
fi
if [ "${1:-}" = auth ] && [ "${2:-}" = list ] && [ "${FAKE_AUTH_OVERVIEW:-}" = 1 ]; then
    shift 2
    scope="${OPENCODE_PROFILE:-default}"
    if [ "$scope" != default ]; then
        [ "$#" = 4 ] && [ "$1" = --server ] || exit 81
        [ "${OPENCODE_PASSWORD:-}" = fake ] || exit 82
        [ "${OPENCODE_SERVER_PASSWORD:-}" = fake ] || exit 83
        target=$(sed -n 's/.*"url":"\([^"]*\)".*/\1/p' "$record")
        [ "$2" = "$target" ] || exit 84
        printf '%s\n' "$2" >> "$XDG_STATE_HOME/fake-client-targets"
        shift 2
    fi
    [ "$#" = 2 ] && [ "$1" = --format ] && [ "$2" = json ] || exit 85
    printf '%s\n' "$scope" >> "$HOME/auth-scopes"
    printf 'SECRET-child-error\n' >&2
    [ ! -f "$HOME/auth-$scope-fail" ] || exit 86
    cat "$HOME/auth-$scope.json"
    exit 0
fi
if [ -f "$HOME/pause-client" ]; then
    printf 'CLIENT_READY\n'
    read -r release
fi
printf 'CONFIG=%s\nDATA=%s\nSTATE=%s\nCACHE=%s\nXDG_CONFIG=%s\n' "$OPENCODE_CONFIG_DIR" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"
if [ -f "$HOME/observe-profile-env" ]; then
    printf '%s' "${TEST_PROFILE_VALUE-}" > "$XDG_STATE_HOME/fake-client-env"
fi
local=0
case "${1:-}" in debug|--help|-h|--version|-v) local=1 ;; esac
attached=0
printed=0
while [ "$#" -gt 0 ]; do
    if [ "$1" = --server ]; then
        [ -f "$record" ] || exit 24
        [ "${OPENCODE_PASSWORD:-}" = fake ] || exit 25
        [ "${OPENCODE_SERVER_PASSWORD:-}" = fake ] || exit 25
        target=$(sed -n 's/.*"url":"\([^"]*\)".*/\1/p' "$record")
        [ "$2" = "$target" ] || exit 26
        printf '%s\n' "$2" >> "$XDG_STATE_HOME/fake-client-targets"
        attached=1
        shift 2
    else
        printf 'ARG=%s\n' "$1"
        printed=1
        shift
    fi
done
[ "$printed" = 1 ] || printf 'ARG=\n'
if [ "$attached" = 0 ] && [ "$local" = 0 ]; then
    "$0" service start
fi
exit 23
"##).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap())
}

#[cfg(unix)]
fn fake_command(home: &Path, path: &str, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_opencode-profile"));
    command
        .args(args)
        .env("PATH", path)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"));
    command
}

#[cfg(unix)]
#[test]
fn profile_env_crud_isolation_and_clone() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Stdio;

    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    let run = |args: &[&str]| {
        let output = invoke(home, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        output.stdout
    };
    for name in ["one", "two"] {
        run(&["create", name]);
    }
    let file = config(home, "one").join(".env");
    assert!(run(&["env", "one", "list"]).is_empty());
    assert!(!file.exists());
    let literal = "  a #b = 'c' \"d\" \\ $HOME  ";
    run(&["env", "one", "add", "TEST_PROFILE_VALUE", literal]);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    run(&["one", "env", "add", "AAA", "not-listed"]);
    assert_eq!(run(&["one", "env", "list"]), b"AAA\nTEST_PROFILE_VALUE\n");
    let exec = |name| {
        let output = fake_command(
            home,
            &path,
            &[
                "exec",
                name,
                "--",
                "sh",
                "-c",
                "printf '%s' \"$TEST_PROFILE_VALUE\"",
            ],
        )
        .env("TEST_PROFILE_VALUE", "inherited")
        .output()
        .unwrap();
        assert!(output.status.success(), "{output:?}");
        output.stdout
    };
    assert_eq!(exec("one"), literal.as_bytes());
    assert_eq!(exec("two"), b"inherited");
    let input = home.join("stdin");
    fs::write(&input, "updated ☃\r\n").unwrap();
    let output = fake_command(home, &path, &["env", "one", "add", "TEST_PROFILE_VALUE"])
        .stdin(Stdio::from(fs::File::open(input).unwrap()))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(exec("one"), "updated ☃".as_bytes());
    run(&["clone", "one", "fresh"]);
    assert!(!config(home, "fresh").join(".env").exists());
    assert_eq!(exec("fresh"), b"inherited");
    for key in ["AAA", "TEST_PROFILE_VALUE", "TEST_PROFILE_VALUE"] {
        run(&["env", "one", "remove", key]);
    }
    assert!(run(&["env", "one", "list"]).is_empty());
    assert_eq!(exec("one"), b"inherited");
}

#[cfg(unix)]
#[test]
fn profile_env_launches_and_invalid_restart() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_desktop(home);
    fs::write(home.join("observe-profile-env"), "").unwrap();
    let call = |args: &[&str]| {
        fake_command(home, &path, args)
            .env("TEST_PROFILE_VALUE", "inherited")
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let output = call(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
    };
    ok(&["create", "hp"]);
    ok(&["env", "hp", "add", "TEST_PROFILE_VALUE", "first"]);
    let s = state(home, "hp");
    for value in ["first", "updated"] {
        ok(&["env", "hp", "add", "TEST_PROFILE_VALUE", value]);
        let output = call(&["run", "hp", "--", "models"]);
        assert_eq!(output.status.code(), Some(23), "{output:?}");
        assert_eq!(
            fs::read_to_string(s.join("fake-client-env")).unwrap(),
            value
        );
        assert_eq!(
            fs::read_to_string(s.join("fake-start-env")).unwrap(),
            "first"
        );
    }
    assert_eq!(fs::read_to_string(s.join("fake-starts")).unwrap(), "1\n");
    let _release = DesktopRelease(home);
    ok(&["desktop", "hp", "--manual"]);
    wait_for_desktop_marker(&home.join("desktop-ready"));
    assert_eq!(
        fs::read_to_string(home.join("desktop-profile-env")).unwrap(),
        "updated"
    );
    ok(&["service", "hp", "restart"]);
    assert_eq!(
        fs::read_to_string(s.join("fake-start-env")).unwrap(),
        "updated"
    );
    assert_eq!(fs::read_to_string(s.join("fake-starts")).unwrap(), "2\n");

    for args in [&["service", "hp", "status"][..], &["services"][..]] {
        let observed = s.join("fake-status-env");
        let _ = fs::remove_file(&observed);
        ok(args);
        assert_eq!(fs::read_to_string(observed).unwrap(), "inherited");
    }
    assert_eq!(
        fs::read_to_string(s.join("fake-stop-env")).unwrap(),
        "inherited"
    );

    let file = config(home, "hp").join(".env");
    fs::write(&file, "OPENCODE_SERVICE_TEST=do-not-disclose\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let rejects = |args: &[&str]| {
        let output = call(args);
        assert!(!output.status.success(), "{args:?}");
        for bytes in [&output.stdout, &output.stderr] {
            assert!(!String::from_utf8_lossy(bytes).contains("do-not-disclose"));
        }
    };
    let record = s.join("opencode/service.json");
    let old_record = fs::read(&record).unwrap();
    rejects(&["service", "hp", "restart"]);
    assert_eq!(fs::read(&record).unwrap(), old_record);
    ok(&["service", "hp", "status"]);
    ok(&["service", "hp", "stop"]);
    assert!(!record.exists());

    let target = home.join("env-target");
    fs::rename(&file, &target).unwrap();
    fs::write(&target, "TEST_PROFILE_VALUE=do-not-disclose\n").unwrap();
    symlink(&target, &file).unwrap();
    rejects(&["env", "hp", "list"]);
    rejects(&["env", "hp", "add", "TEST_PROFILE_VALUE", "replacement"]);
    assert_eq!(
        fs::read(&target).unwrap(),
        b"TEST_PROFILE_VALUE=do-not-disclose\n"
    );
    rejects(&[
        "exec",
        "hp",
        "--",
        "sh",
        "-c",
        "echo \"$TEST_PROFILE_VALUE\"",
    ]);
}

#[cfg(target_os = "linux")]
#[test]
fn profile_env_autostart_keeps_values_out_of_units() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    for marker in ["simulate-unit-callback", "observe-profile-env"] {
        fs::write(home.join(marker), "").unwrap();
    }
    for args in [
        &["create", "hp"][..],
        &[
            "env",
            "hp",
            "add",
            "TEST_PROFILE_VALUE",
            "unit-secret-sentinel",
        ],
        &["service", "hp", "autostart", "enable"],
    ] {
        let output = fake_command(home, &path, args)
            .env_remove("TEST_PROFILE_VALUE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
    }
    assert_eq!(
        fs::read_to_string(state(home, "hp").join("fake-start-env")).unwrap(),
        "unit-secret-sentinel"
    );
    let files = unit_files(home, "hp");
    assert_eq!(files.len(), 1);
    let unit = fs::read_to_string(&files[0]).unwrap();
    assert!(!unit.contains("TEST_PROFILE_VALUE"));
    assert!(!unit.contains("unit-secret-sentinel"));
}

#[cfg(unix)]
#[test]
fn auth_overview_is_scoped_credential_free_and_reuses_services() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    for name in ["two", "one", "broken", "empty"] {
        assert!(invoke(home, &["create", name]).status.success());
    }
    fs::write(home.join("auth-one.json"), r#"[{"id":"provider.one","name":"SECRET-name","connections":[{"type":"credential","id":"SECRET-id","label":"SECRET-label","method":"key"},{"type":"credential","id":"SECRET-id","label":"SECRET-label","method":"oauth","status":{"status":"needs_auth","message":"SECRET-message","url":"SECRET-url"}},{"type":"env","name":"SECRET-variable"}],"token":"SECRET-token"}]"#).unwrap();
    fs::write(home.join("auth-two.json"), r#"[{"id":"provider.two","name":"SECRET","connections":[{"type":"credential","id":"SECRET","label":"SECRET","method":"external"}]}]"#).unwrap();
    fs::write(home.join("auth-empty.json"), "[]").unwrap();
    fs::write(home.join("auth-broken-fail"), "").unwrap();
    fs::write(home.join("auth-default.json"), r#"[{"id":"default.provider","name":"SECRET","connections":[{"type":"env","name":"SECRET"}]}]"#).unwrap();
    for _ in 0..2 {
        let output = fake_command(home, &path, &["auth"])
            .env_remove("OPENCODE_PROFILE")
            .env("FAKE_AUTH_OVERVIEW", "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(output.stderr.is_empty());
        assert!(!stdout.contains("SECRET"));
        for expected in [
            "provider.one",
            "key",
            "oauth",
            "needs re-auth",
            "environment",
            "provider.two",
            "external",
            "Status",
            "default.provider",
            "none configured",
            "Desktop local/default",
            "Desktop selected server",
        ] {
            assert!(stdout.contains(expected), "{stdout}");
        }
        assert!(stdout.find("Profile broken").unwrap() < stdout.find("Profile one").unwrap());
        assert!(stdout.contains("unavailable"));
    }
    for name in ["one", "two", "broken", "empty"] {
        assert_eq!(
            fs::read_to_string(state(home, name).join("fake-starts"))
                .unwrap()
                .trim(),
            "1"
        );
    }
    // Unknown schema is unavailable, without losing other scopes.
    fs::write(home.join("auth-one.json"), r#"{"SECRET":"unexpected"}"#).unwrap();
    let output = fake_command(home, &path, &["auth"])
        .env("FAKE_AUTH_OVERVIEW", "1")
        .env_remove("OPENCODE_PROFILE")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("SECRET"));
    assert!(output.stderr.is_empty());
}

#[cfg(unix)]
#[test]
fn auth_missing_executable_and_help_remain_safe() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "one"]).status.success());
    let empty_path = home.join("empty-bin");
    fs::create_dir(&empty_path).unwrap();
    for args in [&["auth"][..], &["auth", "--help"][..]] {
        let output = fake_command(home, empty_path.to_str().unwrap(), args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8_lossy(&output.stdout);
        if args.len() == 1 {
            assert!(stdout.contains("unavailable"));
        } else {
            assert!(stdout.contains("provider credentials"));
        }
    }
}

#[cfg(unix)]
fn install_fake_desktop(home: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let executable = home.join("bin/opencode-desktop");
    fs::write(
        &executable,
        r#"#!/bin/sh
set -eu
trap 'touch "$HOME/desktop-done"' EXIT
[ "$#" = 0 ] || exit 71
[ "${OPENCODE_PASSWORD+x}" != x ] || exit 72
[ "${OPENCODE_SERVER_PASSWORD+x}" != x ] || exit 73
printf '%s\n' "$OPENCODE_PROFILE" >> "$HOME/desktop-calls"
printf 'CONFIG=%s\nDATA=%s\nSTATE=%s\nCACHE=%s\nXDG_CONFIG=%s\n' "$OPENCODE_CONFIG_DIR" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" > "$HOME/desktop-env"
if [ -f "$HOME/observe-profile-env" ]; then
    printf '%s' "${TEST_PROFILE_VALUE-}" > "$HOME/desktop-profile-env"
fi
echo desktop-stdout
echo desktop-stderr >&2
touch "$HOME/desktop-ready"
i=0
while [ ! -e "$HOME/desktop-release" ] && [ "$i" -lt 100 ]; do
    sleep 0.05
    i=$((i + 1))
done
exit 27
"#,
    )
    .unwrap();
    fs::set_permissions(executable, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn wait_for_desktop_marker(path: &Path) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while !path.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "Missing marker: {path:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(unix)]
struct DesktopRelease<'a>(&'a Path);

#[cfg(unix)]
impl Drop for DesktopRelease<'_> {
    fn drop(&mut self) {
        let _ = fs::write(self.0.join("desktop-release"), "");
        // Also clean up when an assertion fails, without panicking during unwind.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while !self.0.join("desktop-done").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

#[cfg(unix)]
#[test]
fn desktop_assisted_launch_reuses_verified_service_without_credentials() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_desktop(home);
    let mut endpoints = Vec::new();
    for name in ["one", "two"] {
        assert!(invoke(home, &["create", name]).status.success());
        for _ in 0..2 {
            for marker in ["desktop-ready", "desktop-release", "desktop-done"] {
                let _ = fs::remove_file(home.join(marker));
            }
            let release = DesktopRelease(home);
            let output = fake_command(home, &path, &["desktop", name, "--manual"])
                .env("OPENCODE_PASSWORD", "inherited-secret")
                .env("OPENCODE_SERVER_PASSWORD", "inherited-secret")
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            wait_for_desktop_marker(&home.join("desktop-ready"));
            assert!(
                !home.join("desktop-done").exists(),
                "Desktop exited before release"
            );
            let stdout = String::from_utf8(output.stdout).unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert!(!stdout.contains("desktop-stdout"));
            assert!(!stderr.contains("desktop-stderr"));
            let desktop_env = fs::read_to_string(home.join("desktop-env")).unwrap();
            for secret in ["\"password\"", "inherited-secret", "fake"] {
                assert!(!stdout.contains(secret), "{stdout}");
                assert!(!stderr.contains(secret), "{stderr}");
            }
            let record: serde_json::Value = serde_json::from_slice(
                &fs::read(state(home, name).join("opencode/service.json")).unwrap(),
            )
            .unwrap();
            let endpoint = record["url"].as_str().unwrap();
            assert!(stdout.contains(&format!("Endpoint: {endpoint}")));
            assert!(stdout.contains("Settings > Servers > Add server"));
            assert!(stdout.contains("select the added server"));
            assert!(stdout.contains("does not guarantee attachment"));
            assert!(stdout.contains(
                state(home, name)
                    .join("opencode/service.json")
                    .to_str()
                    .unwrap()
            ));
            for expected in [
                format!("CONFIG={}", config(home, name).display()),
                format!("DATA={}", data(home, name).display()),
                format!("STATE={}", state(home, name).display()),
                format!(
                    "CACHE={}",
                    home.join("cache/opencode-profile/profiles")
                        .join(name)
                        .display()
                ),
                format!("XDG_CONFIG={}", config(home, name).join(".xdg").display()),
            ] {
                assert!(desktop_env.contains(&expected), "{desktop_env}");
            }
            endpoints.push(endpoint.to_owned());
            fs::write(home.join("desktop-release"), "").unwrap();
            wait_for_desktop_marker(&home.join("desktop-done"));
            drop(release);
        }
        assert_eq!(
            fs::read_to_string(state(home, name).join("fake-starts"))
                .unwrap()
                .trim(),
            "1"
        );
    }
    assert_eq!(endpoints[0], endpoints[1]);
    assert_eq!(endpoints[2], endpoints[3]);
    assert_ne!(endpoints[0], endpoints[2]);
    assert_eq!(
        fs::read_to_string(home.join("desktop-calls")).unwrap(),
        "one\none\ntwo\ntwo\n"
    );
}

#[cfg(unix)]
#[test]
fn desktop_fails_closed_and_reports_missing_executable() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_desktop(home);
    for args in [
        vec!["desktop", "missing"],
        vec!["desktop", "../bad"],
        vec!["desktop", "one", "--server", "http://example.com"],
        vec!["desktop", "one", "extra"],
    ] {
        assert!(!fake_command(home, &path, &args)
            .output()
            .unwrap()
            .status
            .success());
    }
    assert!(invoke(home, &["create", "one"]).status.success());
    fs::create_dir_all(state(home, "one")).unwrap();
    fs::write(state(home, "one").join("fake-start-fail"), "").unwrap();
    assert!(!fake_command(home, &path, &["desktop", "one", "--manual"])
        .output()
        .unwrap()
        .status
        .success());
    fs::remove_file(state(home, "one").join("fake-start-fail")).unwrap();
    // An unowned native registration must not be adopted.
    fs::create_dir_all(state(home, "one").join("opencode")).unwrap();
    fs::write(
        state(home, "one").join("opencode/service.json"),
        r#"{"url":"http://127.0.0.1:49374","password":"never-print-me"}"#,
    )
    .unwrap();
    let output = fake_command(home, &path, &["desktop", "one", "--manual"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("never-print-me"));
    assert!(!home.join("desktop-calls").exists());

    assert!(invoke(home, &["create", "clean"]).status.success());
    fs::remove_file(home.join("bin/opencode-desktop")).unwrap();
    // Restrict PATH so an installed real Desktop can never be launched.
    for tool in ["mkdir", "sed"] {
        std::os::unix::fs::symlink(format!("/usr/bin/{tool}"), home.join("bin").join(tool))
            .unwrap();
    }
    let isolated_path = home.join("bin").display().to_string();
    let output = fake_command(home, &isolated_path, &["desktop", "clean", "--manual"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("install it and ensure it is in PATH"));
}

#[test]
fn desktop_help_is_local_and_documents_manual_attachment() {
    let dir = TempDir::new().unwrap();
    for args in [vec!["desktop", "--help"], vec!["help", "desktop"]] {
        let output = invoke(dir.path(), &args);
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("Settings > Servers > Add server"));
        assert!(text.contains("No password"));
        assert!(text.contains("--manual"));
        assert!(text.contains("By default"));
        assert!(!text.contains("--experimental-auto-add"));
    }
    assert!(!dir.path().join("config").exists());
}

#[cfg(target_os = "linux")]
fn install_fake_systemctl(home: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let executable = home.join("bin/systemctl");
    fs::write(
        &executable,
        r##"#!/bin/sh
set -eu
[ "$1" = --user ] || exit 2
shift
action=$1
shift
mkdir -p "$HOME/fake-systemd"
printf '%s' "$action" >> "$HOME/fake-systemctl-calls"
for arg in "$@"; do printf ' <%s>' "$arg" >> "$HOME/fake-systemctl-calls"; done
printf '\n' >> "$HOME/fake-systemctl-calls"
if [ -f "$HOME/manager-unavailable" ]; then
    printf 'Failed to connect to bus: synthetic unavailable manager\n' >&2
    exit 1
fi
if [ -f "$HOME/fail-$action" ]; then exit 1; fi
target=''
now=0
for arg in "$@"; do
    case "$arg" in --now) now=1 ;; --*) ;; *) target=$arg ;; esac
done
unit=${target##*/}
store="$HOME/fake-systemd/$unit"
callback() {
    if [ -f "$HOME/simulate-unit-callback" ] && [ -f "$store.source" ]; then
        source=$(cat "$store.source")
        profile_dir=$(dirname "$(dirname "$source")")
        profile=${profile_dir##*/}
        launcher=$(cat "$HOME/test-launcher")
        "$launcher" service "$profile" "$1"
    fi
}
case "$action" in
    enable)
        [ -f "$target" ] || exit 2
        printf '%s\n' "$target" > "$store.source"
        : > "$store.enabled"
        if [ "$now" = 1 ]; then callback start; : > "$store.active"; fi
        ;;
    disable)
        if [ "$now" = 1 ]; then callback stop; rm -f "$store.active"; fi
        rm -f "$store.enabled"
        ;;
    stop) callback stop; rm -f "$store.active" ;;
    is-enabled)
        if [ -f "$store.enabled" ]; then printf 'enabled\n'; else printf 'disabled\n'; exit 1; fi
        ;;
    is-active)
        if [ -f "$store.active" ]; then printf 'active\n'; else printf 'inactive\n'; exit 3; fi
        ;;
    show-environment) printf 'PATH=/synthetic/bin\n' ;;
    show)
        if [ -f "$store.source" ] && { [ -f "$store.enabled" ] || [ -f "$store.active" ]; }; then
            cat "$store.source"
        fi
        ;;
    daemon-reload|link|reset-failed) ;;
    *) printf 'Unexpected fake systemctl action: %s\n' "$action" >&2; exit 2 ;;
esac
"##,
    )
    .unwrap();
    fs::set_permissions(executable, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        home.join("test-launcher"),
        env!("CARGO_BIN_EXE_opencode-profile"),
    )
    .unwrap();
}

#[cfg(target_os = "linux")]
fn unit_files(home: &Path, name: &str) -> Vec<std::path::PathBuf> {
    let dir = config(home, name).join("autostart");
    if !dir.exists() {
        return Vec::new();
    }
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "service"))
        .collect()
}

#[test]
fn help_documents_every_command_without_creating_profiles() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    for args in [vec!["--help"], vec![]] {
        let output = invoke(home, &args);
        let text = if args.is_empty() {
            assert!(!output.status.success());
            String::from_utf8(output.stderr).unwrap()
        } else {
            assert!(output.status.success());
            String::from_utf8(output.stdout).unwrap()
        };
        for command in [
            "create", "list", "show", "run", "exec", "service", "services", "clone", "remove",
            "doctor",
        ] {
            assert!(text.contains(command), "Missing {command}: {text}");
        }
    }
    for command in [
        "create", "list", "show", "run", "exec", "service", "services", "clone", "remove", "doctor",
    ] {
        for args in [vec!["help", command], vec![command, "--help"]] {
            let output = invoke(home, &args);
            assert!(output.status.success(), "{args:?}: {:?}", output.stderr);
            let text = String::from_utf8(output.stdout).unwrap();
            assert!(text.contains("Usage:"), "{text}");
            if command == "exec" {
                assert!(
                    text.contains("sh -c") && text.contains("escape hatch"),
                    "{text}"
                );
            }
            if command == "run" {
                assert!(
                    text.contains("persistent") && text.contains("auth login"),
                    "{text}"
                );
            }
        }
    }
    let output = invoke(home, &["--version"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("opencode-profile {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(!home.join("config").exists());
}

#[test]
fn exec_requires_a_command_and_an_existing_profile() {
    let dir = TempDir::new().unwrap();
    assert!(!invoke(dir.path(), &["exec", "missing", "echo unexpected"])
        .status
        .success());
    assert!(!invoke(dir.path(), &["exec", "hp"]).status.success());
    assert!(
        !invoke(dir.path(), &["exec", "../escape", "echo unexpected"])
            .status
            .success()
    );
}

#[cfg(unix)]
#[test]
fn exec_uses_profile_environment_and_preserves_output_arguments_and_status() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let script = home.join("fake installer.sh");
    fs::write(&script, r#"
printf '%s\n' "$OPENCODE_CONFIG_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$OPENCODE_PROFILE"
printf 'ARG=%s\n' "$@"
printf 'diagnostic\n' >&2
exit 23
"#).unwrap();

    for name in ["hp", "work"] {
        assert!(invoke(home, &["create", name]).status.success());
        let shell_command = format!(
            "sh '{}' 'hello world' '--standalone' '--server=example'",
            script.display()
        );
        for args in [
            vec!["exec", name, shell_command.as_str()],
            vec![
                "exec",
                name,
                "--",
                "sh",
                script.to_str().unwrap(),
                "hello world",
                "--standalone",
                "--server=example",
            ],
        ] {
            let output = invoke(home, &args);
            assert_eq!(output.status.code(), Some(23));
            assert_eq!(output.stderr, b"diagnostic\n");
            let expected = format!(
                "{}\n{}\n{}\n{}\n{}\n{name}\nARG=hello world\nARG=--standalone\nARG=--server=example\n",
                config(home, name).display(),
                config(home, name).join(".xdg").display(),
                data(home, name).display(),
                home.join("state/opencode-profile/profiles").join(name).display(),
                home.join("cache/opencode-profile/profiles").join(name).display(),
            );
            assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        }
    }
}

#[test]
fn xdg_ignore_command_lists_adds_and_removes_tools() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());

    let empty = invoke(home, &["hp", "xdg-ignore"]);
    assert!(empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stdout).contains("No tools ignore"));

    assert!(
        invoke(home, &["hp", "xdg-ignore", "add", "podman", "buildah"])
            .status
            .success()
    );
    let shown = invoke(home, &["xdg-ignore", "hp", "show"]);
    assert!(shown.status.success());
    let stdout = String::from_utf8_lossy(&shown.stdout);
    assert!(stdout.contains("podman") && stdout.contains("buildah"));

    assert!(invoke(home, &["hp", "xdg-ignore", "remove", "podman"])
        .status
        .success());
    let settings = fs::read_to_string(config(home, "hp").join("opencode-profile.json")).unwrap();
    let value: serde_json::Value = serde_json::from_str(&settings).unwrap();
    assert_eq!(value["xdg_ignore"], serde_json::json!(["buildah"]));
    assert!(!invoke(home, &["hp", "xdg-ignore", "add", "../bad"])
        .status
        .success());
    assert!(!invoke(home, &["hp", "xdg-ignore", "remove", "podman"])
        .status
        .success());
}

#[cfg(unix)]
#[test]
fn exec_xdg_ignore_keeps_listed_tools_on_host_xdg() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for tool in ["ignored-tool", "other-tool"] {
        let path = bin.join(tool);
        fs::write(
            &path,
            r#"#!/bin/sh
printf 'ARGS=%s\n' "$*"
printf 'CONFIG=%s\nDATA=%s\nSTATE=%s\nCACHE=%s\n' "${XDG_CONFIG_HOME-unset}" "${XDG_DATA_HOME-unset}" "${XDG_STATE_HOME-unset}" "${XDG_CACHE_HOME-unset}"
"#,
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let settings = config(home, "hp").join("opencode-profile.json");
    fs::write(&settings, r#"{"xdg_ignore":["ignored-tool","other-tool"]}"#).unwrap();
    let run = |args: &[&str]| fake_command(home, &path, args).output().unwrap();
    let host_xdg = format!(
        "ARGS=hello world\nCONFIG={}\nDATA={}\nSTATE={}\nCACHE={}\n",
        home.join("config").display(),
        home.join("data").display(),
        home.join("state").display(),
        home.join("cache").display(),
    );
    let output = run(&["exec", "hp", "--", "ignored-tool", "hello world"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), host_xdg);
    let shell_output = run(&["exec", "hp", "ignored-tool hello world"]);
    assert!(shell_output.status.success());
    assert_eq!(String::from_utf8(shell_output.stdout).unwrap(), host_xdg);
    let profile_xdg = format!(
        "CONFIG={}\nDATA={}\nSTATE={}\nCACHE={}\n",
        config(home, "hp").join(".xdg").display(),
        data(home, "hp").display(),
        state(home, "hp").display(),
        home.join("cache/opencode-profile/profiles/hp").display(),
    );
    let output = run(&["exec", "hp", "--", "other-tool"]);
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .starts_with("ARGS=\n"));
    // Removing a tool from the list drops its stale shim even while other shims remain.
    fs::write(&settings, r#"{"xdg_ignore":["ignored-tool"]}"#).unwrap();
    let output = run(&["exec", "hp", "--", "other-tool"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .split_once('\n')
            .unwrap()
            .1,
        profile_xdg
    );
    // An unset host XDG variable stays unset for ignored tools.
    let output = Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
        .args(["exec", "hp", "--", "ignored-tool"])
        .env("HOME", home)
        .env("PATH", &path)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env_remove("XDG_CACHE_HOME")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("CACHE=unset\n"));
    // Invalid configuration and unsafe entries fail closed.
    fs::write(&settings, "not json").unwrap();
    assert!(!run(&["exec", "hp", "true"]).status.success());
    fs::write(&settings, r#"{"xdg_ignore":["../escape"]}"#).unwrap();
    assert!(!run(&["exec", "hp", "true"]).status.success());
    fs::write(&settings, r#"{"xdg_ignore":[]}"#).unwrap();
    assert!(run(&["exec", "hp", "true"]).status.success());
    let target = home.join("settings-target.json");
    fs::write(&target, r#"{"xdg_ignore":[]}"#).unwrap();
    fs::remove_file(&settings).unwrap();
    std::os::unix::fs::symlink(&target, &settings).unwrap();
    assert!(!run(&["exec", "hp", "true"]).status.success());
}

#[cfg(unix)]
#[test]
fn exec_rejects_symlinked_profile_paths() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());
    let outside = home.join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, config(home, "hp").join(".xdg")).unwrap();
    let output = invoke(home, &["exec", "hp", "echo unexpected"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(fs::read_dir(outside).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn skills_installs_through_the_official_installer_into_the_profile() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let calls = home.join("npx-calls");
    let npx = bin.join("npx");
    fs::write(
        &npx,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{}'
mkdir -p "$HOME/.agents/skills/alpha" "$HOME/.agents/skills/beta"
printf -- '---\nname: alpha\n---\n' > "$HOME/.agents/skills/alpha/SKILL.md"
printf -- '---\nname: beta\n---\n' > "$HOME/.agents/skills/beta/SKILL.md"
"#,
            calls.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&npx, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
            .args(args)
            .env("HOME", home)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .output()
            .unwrap()
    };
    let profile = config(home, "hp");
    let dest = profile.join("skills/mattpocock");

    let catalog = |profile_first: bool| {
        let args = if profile_first {
            ["hp", "skills"]
        } else {
            ["skills", "hp"]
        };
        let output = run(&args);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let initial = catalog(false);
    assert_eq!(initial, catalog(true));
    assert_eq!(initial.matches("○ not installed").count(), 2);
    assert!(initial.contains("mattpocock") && initial.contains("RTK"));
    assert!(initial.contains("skills hp install") && initial.contains("skills hp uninstall"));
    assert!(!calls.exists());
    assert!(!profile.join("skills").exists());

    let first = run(&["skills", "install", "hp", "mattpocock"]);
    assert!(first.status.success(), "{first:?}");
    assert!(dest.join("alpha/SKILL.md").is_file());
    assert!(dest.join("beta/SKILL.md").is_file());
    assert!(dest.join(".managed").is_file());
    assert!(!profile.join(".agents").exists());
    assert!(
        String::from_utf8_lossy(&first.stdout).contains(dest.to_str().unwrap()),
        "output should name the install directory"
    );
    assert_eq!(
        fs::read_to_string(&calls).unwrap(),
        "-y skills@latest add mattpocock/skills -a opencode -g -y\n"
    );

    let catalog = catalog(false);
    assert!(catalog
        .lines()
        .any(|line| line.contains("mattpocock") && line.contains("✓ installed")));
    assert!(catalog
        .lines()
        .any(|line| line.contains("RTK") && line.contains("○ not installed")));
    fs::write(dest.join("obsolete"), "old").unwrap();
    assert!(run(&["skills", "update", "hp"]).status.success());
    assert!(!dest.join("obsolete").exists());
    let custom = profile.join("skills/custom");
    fs::create_dir(&custom).unwrap();
    fs::write(custom.join("SKILL.md"), "custom").unwrap();
    let listed = run(&["skills", "list", "hp"]);
    assert!(listed.status.success());
    assert_eq!(
        String::from_utf8_lossy(&listed.stdout).trim(),
        "custom\nmattpocock/alpha\nmattpocock/beta"
    );
    fs::remove_file(dest.join(".managed")).unwrap();
    for action in ["install", "update", "uninstall"] {
        assert!(!run(&["skills", action, "hp", "mattpocock"])
            .status
            .success());
    }
    assert!(dest.join("alpha/SKILL.md").is_file());
    fs::write(dest.join(".managed"), "").unwrap();
    assert!(run(&["skills", "uninstall", "hp", "mattpocock"])
        .status
        .success());
    assert!(!dest.exists());
    assert!(custom.join("SKILL.md").is_file());
    assert!(run(&["skills", "uninstall", "hp", "mattpocock"])
        .status
        .success());
    assert_eq!(fs::read_to_string(calls).unwrap().lines().count(), 2);
}

#[cfg(unix)]
#[test]
fn skills_accepts_profile_first_syntax_and_multiple_collections() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());
    assert!(invoke(
        home,
        &["hp", "env", "add", "SKILLS_TEST_SAVED_ONLY", "private"]
    )
    .status
    .success());
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let calls = home.join("npx-calls");
    let npx = bin.join("npx");
    fs::write(
        &npx,
        format!(
            r#"#!/bin/sh
test -z "${{SKILLS_TEST_SAVED_ONLY+x}}" || exit 23
printf '%s\n' "$*" >> '{}'
mkdir -p "$HOME/.agents/skills/alpha"
printf -- '---\nname: alpha\n---\n' > "$HOME/.agents/skills/alpha/SKILL.md"
case "$4" in
  overlap/skills)
    if test -f '{}/fail'; then exit 24; fi
    if test -f '{}/empty'; then rm -rf "$HOME/.agents/skills/alpha"; fi
    if test -f '{}/collision'; then mkdir "$HOME/.agents/skills/repo"; fi
    ;;
esac
"#,
            calls.display(),
            home.display(),
            home.display(),
            home.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&npx, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
            .args(args)
            .env("HOME", home)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .output()
            .unwrap()
    };
    let profile = config(home, "hp");

    assert!(run(&["skills", "hp", "install", "mattpocock"])
        .status
        .success());
    assert!(run(&["skills", "hp", "install", "other"]).status.success());
    assert!(run(&["skills", "hp", "install", "owner/repo"])
        .status
        .success());
    assert!(profile.join("skills/mattpocock/alpha/SKILL.md").is_file());
    assert!(profile.join("skills/other/alpha/SKILL.md").is_file());
    assert!(profile.join("skills/owner/repo/alpha/SKILL.md").is_file());
    assert_eq!(
        fs::read_to_string(&calls).unwrap(),
        "-y skills@latest add mattpocock/skills -a opencode -g -y\n\
         -y skills@latest add other/skills -a opencode -g -y\n\
         -y skills@latest add owner/repo -a opencode -g -y\n"
    );

    let shown = run(&["skills", "hp", "show"]);
    assert!(shown.status.success());
    let shown_text = String::from_utf8_lossy(&shown.stdout);
    assert!(shown_text.contains("mattpocock/alpha"));
    assert!(shown_text.contains("other/alpha"));
    assert!(shown_text.contains("owner/repo/alpha"));
    let prefixed = run(&["hp", "skills", "show"]);
    assert!(prefixed.status.success());
    assert_eq!(prefixed.stdout, shown.stdout);
    assert!(run(&["hp", "show"]).status.success());

    assert!(run(&["skills", "hp", "uninstall", "other"])
        .status
        .success());
    assert!(!profile.join("skills/other").exists());
    assert!(profile.join("skills/mattpocock/alpha/SKILL.md").is_file());
    assert!(run(&["skills", "hp", "uninstall", "owner/repo"])
        .status
        .success());
    assert!(!profile.join("skills/owner").exists());

    let calls_before = fs::read_to_string(&calls).unwrap();
    assert!(!run(&["skills", "hp", "install", "../escape"])
        .status
        .success());
    assert_eq!(fs::read_to_string(&calls).unwrap(), calls_before);
    assert!(!run(&["skills", "hp", "show", "extra"]).status.success());

    let change = |action, collection| {
        let output = run(&["skills", "hp", action, collection]);
        assert!(output.status.success(), "{output:?}");
    };
    for (owner, child, skill, owner_first) in [
        ("rtk", "rtk/example", "rtk/SKILL.md", true),
        ("overlap", "overlap/repo", "alpha/SKILL.md", false),
    ] {
        let parent = profile.join("skills").join(owner);
        let parent_skill = parent.join(skill);
        let child_skill = profile.join("skills").join(child).join("alpha/SKILL.md");
        if owner_first {
            change("install", owner);
            change("install", child);
        } else {
            change("install", child);
            fs::remove_file(parent.join(".collections")).unwrap(); // Legacy container.
            let manual = parent.join("manual");
            fs::write(&manual, "unmanaged").unwrap();
            assert!(!run(&["skills", "hp", "install", owner]).status.success());
            assert_eq!(fs::read_to_string(&manual).unwrap(), "unmanaged");
            fs::remove_file(manual).unwrap();
            change("install", owner);
        }
        change("update", child);
        assert!(parent_skill.is_file());
        fs::write(&child_skill, "child").unwrap();
        if !owner_first {
            fs::write(&parent_skill, "previous").unwrap();
            for trigger in ["fail", "empty", "collision"] {
                fs::write(home.join(trigger), "").unwrap();
                assert!(!run(&["skills", "hp", "update", owner]).status.success());
                assert_eq!(fs::read_to_string(&parent_skill).unwrap(), "previous");
                assert_eq!(fs::read_to_string(&child_skill).unwrap(), "child");
                fs::remove_file(home.join(trigger)).unwrap();
            }
        }
        change("update", owner);
        assert_eq!(fs::read_to_string(&child_skill).unwrap(), "child");
        change("uninstall", owner);
        assert!(!parent_skill.exists());
        assert_eq!(fs::read_to_string(&child_skill).unwrap(), "child");
        change("install", owner);
        change("uninstall", child);
        assert!(!child_skill.exists());
        assert!(parent_skill.is_file());
        change("uninstall", owner);
        assert!(!parent.exists());
    }
}

#[test]
fn skills_manages_bundled_rtk_without_an_external_installer() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    for profile in ["hp", "work"] {
        assert!(invoke(home, &["create", profile]).status.success());
    }
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
            .args(args)
            .env("HOME", home)
            .env("PATH", home.join("no-bin"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .output()
            .unwrap()
    };
    let dest = config(home, "hp").join("skills/rtk");
    let legacy_skill = dest.join("SKILL.md");
    let skill = dest.join("rtk/SKILL.md");
    fs::create_dir_all(&dest).unwrap();
    fs::write(&legacy_skill, "manual").unwrap();
    for action in ["install", "update", "uninstall"] {
        assert!(!run(&["hp", "skills", action, "rtk"]).status.success());
    }
    assert_eq!(fs::read_to_string(&legacy_skill).unwrap(), "manual");
    fs::remove_dir_all(&dest).unwrap();

    let url = "https://github.com/rtk-ai/rtk";
    let added = run(&["hp", "skills", "install", url]);
    assert!(added.status.success(), "{added:?}");
    assert!(dest.join(".managed").is_file());
    let bundled = fs::read_to_string(&skill).unwrap();
    assert!(bundled.starts_with("---\nname: rtk\ndescription:"));
    assert!(bundled.contains("rtk git status"));
    let shown = run(&["hp", "skills", "show"]);
    assert!(shown.status.success(), "{shown:?}");
    assert_eq!(shown.stdout, b"rtk/rtk\n");
    assert!(!config(home, "work").join("skills/rtk").exists());
    assert!(!home.join(".agents").exists());

    fs::rename(&skill, &legacy_skill).unwrap();
    fs::remove_dir(skill.parent().unwrap()).unwrap();
    assert!(run(&["hp", "skills", "update", "rtk"]).status.success());
    assert!(!legacy_skill.exists());
    assert_eq!(fs::read_to_string(&skill).unwrap(), bundled);
    assert!(run(&["hp", "skills", "uninstall", url]).status.success());
    assert!(!dest.exists());

    let added = run(&["skills", "hp", "install", "RTK"]);
    assert!(added.status.success(), "{added:?}");
    for (profile, status) in [("hp", "✓ installed"), ("work", "○ not installed")] {
        let output = run(&["skills", profile]);
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line.contains("RTK") && line.contains(status)));
    }
    let removed = run(&["skills", "uninstall", "hp", "RTK"]);
    assert!(removed.status.success(), "{removed:?}");
    assert!(!dest.exists());
}

#[test]
fn skills_require_existing_profiles_and_valid_arguments() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    for action in ["install", "uninstall", "list", "update"] {
        assert!(!invoke(home, &["skills", action]).status.success());
    }
    for action in ["install", "uninstall", "update"] {
        assert!(!invoke(home, &["skills", action, "missing", "rtk"])
            .status
            .success());
    }
    assert!(!invoke(home, &["skills", "hp", "extra"]).status.success());
    assert!(!invoke(home, &["skills", "missing"]).status.success());
    assert!(invoke(home, &["create", "hp"]).status.success());
    for action in ["install", "uninstall"] {
        assert!(!invoke(home, &["skills", "hp", action]).status.success());
    }
    for action in ["add", "remove"] {
        assert!(!invoke(home, &["skills", "hp", action, "rtk"])
            .status
            .success());
        assert!(!invoke(home, &["skills", action, "hp", "rtk"])
            .status
            .success());
    }
    let output = invoke(home, &["skills", "list", "hp"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("No skills installed"));
}

#[cfg(unix)]
#[test]
fn skills_refuse_symlinked_directories_and_skip_linked_skills() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());
    let outside = home.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join(".managed"), "").unwrap();
    fs::write(outside.join("SKILL.md"), "untouched").unwrap();
    let skills = config(home, "hp").join("skills");
    symlink(&outside, &skills).unwrap();
    for action in ["install", "update", "uninstall"] {
        assert!(!invoke(home, &["skills", action, "hp", "mattpocock"])
            .status
            .success());
    }
    assert!(!invoke(home, &["skills", "list", "hp"]).status.success());
    fs::remove_file(&skills).unwrap();
    fs::create_dir(&skills).unwrap();
    symlink(&outside, skills.join("mattpocock")).unwrap();
    for action in ["install", "update", "uninstall"] {
        assert!(!invoke(home, &["skills", action, "hp", "mattpocock"])
            .status
            .success());
    }
    let listed = invoke(home, &["skills", "list", "hp"]);
    assert!(listed.status.success());
    assert!(String::from_utf8_lossy(&listed.stdout).contains("No skills installed"));
    assert_eq!(
        fs::read_to_string(outside.join("SKILL.md")).unwrap(),
        "untouched"
    );
}

#[test]
fn inspection_commands_display_tables() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["list"]).stdout.is_empty());
    assert!(invoke(home, &["create", "demo"]).status.success());

    for (args, labels) in [
        (
            vec!["list"],
            vec!["◈ Profile", "● Status", "✓ ready", "demo"],
        ),
        (
            vec!["show", "demo"],
            vec![
                "Field",
                "Value",
                "CLI preferences",
                ".xdg/opencode/cli.json",
            ],
        ),
        (
            vec!["doctor"],
            vec![
                "Check",
                "Value",
                "Config root",
                "State root",
                "Cache root",
                "demo",
            ],
        ),
    ] {
        let output = invoke(home, &args);
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(
            !text.contains('\x1b'),
            "Piped output must not contain ANSI codes: {text}"
        );
        assert!(
            text.contains('╭') && text.contains('│') && text.contains('╯'),
            "{text}"
        );
        for label in labels {
            assert!(text.contains(label), "Missing {label}: {text}");
        }
        assert!(text.contains("auth unverified"), "{text}");
    }
}

#[cfg(unix)]
#[test]
fn apps_lists_profile_applications_and_clean_removes_selected_directories() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["create", "hp"]).status.success());
    let containers = data(home, "hp").join("containers");
    fs::create_dir_all(containers.join("storage")).unwrap();
    fs::write(containers.join("storage/blob"), vec![0; 2048]).unwrap();
    fs::set_permissions(
        containers.join("storage"),
        fs::Permissions::from_mode(0o500),
    )
    .unwrap();
    let data_opencode = data(home, "hp").join("opencode");
    fs::create_dir(&data_opencode).unwrap();
    let cache_opencode = home.join("cache/opencode-profile/profiles/hp/opencode");
    fs::create_dir_all(&cache_opencode).unwrap();

    let listed = invoke(home, &["apps", "hp"]);
    assert!(listed.status.success());
    let text = String::from_utf8(listed.stdout.clone()).unwrap();
    for value in [
        "Root",
        "Application",
        "Size",
        "containers",
        "2.0 KiB",
        "opencode",
        "cache",
    ] {
        assert!(text.contains(value), "missing {value} in:\n{text}");
    }
    let prefixed = invoke(home, &["hp", "apps"]);
    assert!(prefixed.status.success());
    assert_eq!(prefixed.stdout, listed.stdout);
    assert!(!invoke(home, &["apps", "missing"]).status.success());

    assert!(!invoke(home, &["clean", "hp"]).status.success());
    let partial = invoke(
        home,
        &[
            "clean",
            "hp",
            "--data",
            "containers",
            "--cache",
            "not-installed",
            "--yes",
        ],
    );
    assert!(!partial.status.success());
    assert!(containers.is_dir());
    let dry = invoke(home, &["hp", "clean", "--data", "containers"]);
    assert!(dry.status.success());
    assert!(String::from_utf8_lossy(&dry.stdout).contains("would remove"));
    assert!(containers.is_dir());
    let cleaned = invoke(home, &["clean", "hp", "--data", "containers", "--yes"]);
    assert!(cleaned.status.success());
    assert!(!containers.exists());
    assert!(data_opencode.is_dir());
    assert!(
        !invoke(home, &["clean", "hp", "--data", "containers", "--yes"])
            .status
            .success()
    );
    assert!(!invoke(home, &["clean", "hp", "--data", "../escape"])
        .status
        .success());

    let outside = home.join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, data(home, "hp").join("linked")).unwrap();
    assert!(!invoke(home, &["clean", "hp", "--data", "linked", "--yes"])
        .status
        .success());
    assert!(outside.is_dir());
    fs::remove_file(data(home, "hp").join("linked")).unwrap();

    let cleaned_cache = invoke(home, &["clean", "hp", "--cache", "opencode", "--yes"]);
    assert!(cleaned_cache.status.success());
    assert!(!cache_opencode.exists());
}

#[test]
fn profile_first_order_works_for_create_clone_and_remove() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    assert!(invoke(home, &["hp", "create"]).status.success());
    assert!(config(home, "hp").is_dir());
    assert!(invoke(home, &["hp", "clone", "work"]).status.success());
    assert!(config(home, "work").is_dir());
    assert!(invoke(home, &["hp", "remove", "--yes"]).status.success());
    assert!(!config(home, "hp").exists());
    assert!(config(home, "work").is_dir());
}

#[test]
fn create_validation_and_clone_excludes_secrets_and_data() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    for invalid in ["../escape", "-bad", "bad name", "é", "a/b", &"a".repeat(65)] {
        assert!(!invoke(home, &["create", invalid]).status.success());
    }
    assert!(invoke(home, &["create", "hp"]).status.success());
    assert!(config(home, "hp").join("opencode.json").exists());
    assert!(!invoke(home, &["create", "hp"]).status.success());
    fs::write(config(home, "hp").join("opencode.json"),
        r#"{"theme":"dark","model":"example/model","provider":{"secret":"private"},"other":"secret"}"#).unwrap();
    fs::write(config(home, "hp").join("auth.json"), "private").unwrap();
    fs::write(data(home, "hp").join("credential.txt"), "private").unwrap();
    assert!(invoke(home, &["clone", "hp", "work"]).status.success());
    let cloned = fs::read_to_string(config(home, "work").join("opencode.json")).unwrap();
    assert!(cloned.contains("dark") && cloned.contains("example/model"));
    assert!(!cloned.contains("secret") && !cloned.contains("provider"));
    assert!(!config(home, "work").join("auth.json").exists());
    assert!(!data(home, "work").join("credential.txt").exists());
    assert!(!invoke(home, &["remove", "work"]).status.success());
    assert!(invoke(home, &["remove", "work", "--yes"]).status.success());
    assert!(!config(home, "work").exists());
    assert!(config(home, "hp").exists());
}

#[test]
fn legacy_roots_are_not_discovered_or_modified() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let legacy = home.join("config/opencode-multi/profiles/hp");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("auth.json"), "legacy credential sentinel").unwrap();
    let output = invoke(home, &["list"]);
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(invoke(home, &["create", "hp"]).status.success());
    assert!(config(home, "hp").join("opencode.json").exists());
    assert_eq!(
        fs::read_to_string(legacy.join("auth.json")).unwrap(),
        "legacy credential sentinel"
    );
}

#[cfg(unix)]
#[test]
fn run_isolates_profiles_and_forwards_arguments_and_exit_code() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    for name in ["hp", "work"] {
        assert!(invoke(home, &["create", name]).status.success());
    }
    let path = install_fake_opencode(home);
    let routes: &[(&[&str], &str)] = &[
        (&[], "ARG=\n"),
        (&["auth", "list"], "ARG=auth\nARG=list\n"),
        (&["debug", "paths", "db"], "ARG=debug\nARG=paths\nARG=db\n"),
        (
            &["run", "--model", "example/model", "hello world"],
            "ARG=run\nARG=--model\nARG=example/model\nARG=hello world\n",
        ),
    ];
    let mut outputs = Vec::new();
    for name in ["hp", "work"] {
        for (route, expected) in routes {
            let output = Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
                .args(["run", name, "--"])
                .args(*route)
                .env("PATH", &path)
                .env("HOME", home)
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env("XDG_DATA_HOME", home.join("data"))
                .env("XDG_STATE_HOME", home.join("state"))
                .env("XDG_CACHE_HOME", home.join("cache"))
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(23));
            let text = String::from_utf8(output.stdout).unwrap();
            assert!(text.contains(&format!("CONFIG={}\n", config(home, name).display())));
            assert!(text.contains(&format!("DATA={}\n", data(home, name).display())));
            assert!(text.contains(&format!(
                "STATE={}\n",
                home.join("state/opencode-profile/profiles")
                    .join(name)
                    .display()
            )));
            assert!(text.contains(&format!(
                "CACHE={}\n",
                home.join("cache/opencode-profile/profiles")
                    .join(name)
                    .display()
            )));
            assert!(text.contains(&format!(
                "XDG_CONFIG={}\n",
                config(home, name).join(".xdg").display()
            )));
            assert!(text.ends_with(expected), "{text}");
            if *route == ["debug", "paths", "db"] {
                outputs.push(text);
            }
        }
    }
    assert_ne!(outputs[0], outputs[1]);
    for args in [
        vec!["run", "hp", "--", "unknown-command"],
        vec!["run", "hp", "--", "--log-level", "info", "unknown-command"],
        vec!["run", "hp", "--", "auth", "list", "--server=localhost"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_opencode-profile"))
            .args(&args)
            .env("PATH", &path)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
    }
    assert!(!data(home, "hp").join("opencode").exists()); // Fake executable never writes credentials.
}

#[test]
fn create_does_not_import_other_opencode_configs() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join("config/opencode")).unwrap();
    fs::write(
        home.join("config/opencode/opencode.json"),
        r#"{"theme":"light","provider":{"token":"secret"}}"#,
    )
    .unwrap();
    assert!(invoke(home, &["create", "test"]).status.success());
    let content = fs::read_to_string(config(home, "test").join("opencode.json")).unwrap();
    assert!(!content.contains("light"));
    assert!(!content.contains("secret"));
}

#[cfg(unix)]
#[test]
fn persistent_services_reuse_are_separate_and_have_lifecycle_controls() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    for name in ["hp", "work"] {
        assert!(invoke(home, &["create", name]).status.success());
        assert!(fake_command(home, &path, &["service", name, "status"])
            .output()
            .unwrap()
            .status
            .success());
        assert!(!state(home, name).join("fake-calls").exists());
        for _ in 0..2 {
            let output = fake_command(home, &path, &["run", name, "--", "auth", "list"])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(23), "{:?}", output.stderr);
        }
        assert_eq!(
            fs::read_to_string(state(home, name).join("fake-starts"))
                .unwrap()
                .trim(),
            "1"
        );
        assert!(fake_command(home, &path, &["service", name, "start"])
            .output()
            .unwrap()
            .status
            .success());
        assert_eq!(
            fs::read_to_string(state(home, name).join("fake-starts"))
                .unwrap()
                .trim(),
            "1"
        );
    }
    let read_registration = |name| {
        serde_json::from_str::<serde_json::Value>(
            &fs::read_to_string(state(home, name).join("opencode/service.json")).unwrap(),
        )
        .unwrap()
    };
    assert_ne!(
        read_registration("hp")["url"],
        read_registration("work")["url"]
    );
    assert!(fake_command(home, &path, &["service", "hp", "restart"])
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(
        fs::read_to_string(state(home, "hp").join("fake-starts"))
            .unwrap()
            .trim(),
        "2"
    );
    for _ in 0..2 {
        assert!(fake_command(home, &path, &["service", "hp", "stop"])
            .output()
            .unwrap()
            .status
            .success());
    }
    assert!(!state(home, "hp").join("opencode/service.json").exists());
    assert!(state(home, "work").join("opencode/service.json").exists());
}

#[cfg(unix)]
#[test]
fn concurrent_clients_start_one_service_and_removal_stops_it() {
    use std::process::Stdio;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    let children: Vec<_> = (0..4)
        .map(|_| {
            fake_command(home, &path, &["run", "hp", "--", "models"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(23),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_eq!(
        fs::read_to_string(state(home, "hp").join("fake-starts"))
            .unwrap()
            .trim(),
        "1"
    );
    fs::write(state(home, "hp").join("fake-stop-fail"), "").unwrap();
    assert!(!fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(config(home, "hp").exists());
    assert!(state(home, "hp").join("opencode/service.json").exists());
    fs::remove_file(state(home, "hp").join("fake-stop-fail")).unwrap();
    assert!(fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!config(home, "hp").exists());
    assert!(!state(home, "hp").exists());
}

#[cfg(unix)]
#[test]
fn local_and_rejected_routes_do_not_start_services() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    for args in [
        vec!["run", "hp", "--", "debug", "paths", "db"],
        vec!["run", "hp", "--", "--help"],
        vec!["run", "hp", "--", "--version"],
        vec![
            "run",
            "hp",
            "--",
            "auth",
            "list",
            "--server=http://example.invalid",
        ],
        vec!["run", "hp", "--", "--standalone=true"],
        vec!["run", "hp", "--", "--no-standalone=false"],
        vec!["run", "hp", "--", "unknown-command"],
    ] {
        let output = fake_command(home, &path, &args).output().unwrap();
        if args.iter().any(|arg| {
            arg.starts_with("--server=")
                || arg.starts_with("--standalone=")
                || arg.starts_with("--no-standalone=")
                || *arg == "unknown-command"
        }) {
            assert!(!output.status.success(), "{args:?}");
        }
        assert!(!state(home, "hp").join("fake-calls").exists(), "{args:?}");
    }
}

#[cfg(unix)]
#[test]
fn startup_failure_prevents_client_launch() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    fs::create_dir_all(state(home, "hp")).unwrap();
    fs::write(state(home, "hp").join("fake-start-fail"), "").unwrap();
    let output = fake_command(home, &path, &["run", "hp"]).output().unwrap();
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("CONFIG="));
    assert!(!state(home, "hp").join("opencode/service.json").exists());
}

#[cfg(unix)]
#[test]
fn changed_roots_and_foreign_registration_are_rejected() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    assert!(fake_command(home, &path, &["service", "hp", "start"])
        .output()
        .unwrap()
        .status
        .success());
    let before = fs::read(state(home, "hp").join("fake-calls")).unwrap();
    for key in ["XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"] {
        let output = fake_command(home, &path, &["run", "hp"])
            .env(key, home.join(format!("other-{key}")))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{key}");
        assert_eq!(
            fs::read(state(home, "hp").join("fake-calls")).unwrap(),
            before
        );
    }
    let record = state(home, "hp").join("opencode/service.json");
    let mut foreign: serde_json::Value =
        serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    foreign["url"] = serde_json::json!("http://127.0.0.1:1");
    fs::write(&record, serde_json::to_vec(&foreign).unwrap()).unwrap();
    for args in [
        vec!["run", "hp"],
        vec!["service", "hp", "stop"],
        vec!["remove", "hp", "--yes"],
    ] {
        assert!(
            !fake_command(home, &path, &args)
                .output()
                .unwrap()
                .status
                .success(),
            "{args:?}"
        );
    }
    assert_eq!(
        fs::read(state(home, "hp").join("fake-calls")).unwrap(),
        before
    );
    assert!(config(home, "hp").exists());
}

#[cfg(unix)]
#[test]
fn unmanaged_and_symlinked_service_registration_are_rejected() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    let record = state(home, "hp").join("opencode/service.json");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, "{}").unwrap();
    assert!(!fake_command(home, &path, &["service", "hp", "start"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!state(home, "hp").join("fake-calls").exists());
    fs::remove_file(&record).unwrap();
    let outside = home.join("outside-service.json");
    fs::write(&outside, "sentinel").unwrap();
    symlink(&outside, &record).unwrap();
    assert!(!fake_command(home, &path, &["service", "hp", "stop"])
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(fs::read_to_string(outside).unwrap(), "sentinel");
    assert!(!state(home, "hp").join("fake-calls").exists());
}

#[cfg(unix)]
#[test]
fn delayed_client_cannot_resurrect_a_removed_service() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::Duration;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    fs::write(home.join("pause-client"), "").unwrap();
    let mut child = fake_command(home, &path, &["run", "hp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (send, recv) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let result = reader.read_line(&mut line);
        let _ = send.send((result, line));
        std::io::copy(&mut reader, &mut std::io::sink()).unwrap();
    });
    let ready = recv.recv_timeout(Duration::from_secs(10));
    if ready.is_err() {
        child.kill().unwrap();
        child.wait().unwrap();
        panic!("Client failed to reach deterministic startup barrier");
    }
    assert_eq!(ready.unwrap().1, "CLIENT_READY\n");
    let removal = fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"continue\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    reader.join().unwrap();
    assert!(
        removal.status.success(),
        "{}",
        String::from_utf8_lossy(&removal.stderr)
    );
    assert!(!output.status.success());
    assert!(!config(home, "hp").exists());
    assert!(!data(home, "hp").exists());
    assert!(!state(home, "hp").exists());
}

#[cfg(unix)]
#[test]
fn help_shaped_prompt_does_not_bypass_service_identity_checks() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    assert!(fake_command(home, &path, &["service", "hp", "start"])
        .output()
        .unwrap()
        .status
        .success());
    fs::write(
        state(home, "hp").join("opencode-profile-service.json"),
        "{}",
    )
    .unwrap();
    let before = fs::read(state(home, "hp").join("fake-calls")).unwrap();
    let output = fake_command(home, &path, &["run", "hp", "--", "--prompt", "--help"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        fs::read(state(home, "hp").join("fake-calls")).unwrap(),
        before
    );
}

#[cfg(target_os = "linux")]
#[test]
fn autostart_generates_private_isolated_units_without_credentials() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    for _ in 0..2 {
        let output = fake_command(home, &path, &["service", "hp", "autostart", "enable"])
            .env("OPENAI_API_KEY", "sensitive-test-sentinel")
            .env("OPENCODE_SERVER_PASSWORD", "password-test-sentinel")
            .env("OPENCODE_EXPERIMENTAL_BACKGROUND_SUBAGENTS", "true")
            .env("OPENCODE_ENABLE_EXA", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let files = unit_files(home, "hp");
    assert_eq!(files.len(), 1);
    assert_eq!(
        fs::metadata(&files[0]).unwrap().permissions().mode() & 0o077,
        0
    );
    let unit = fs::read_to_string(&files[0]).unwrap();
    for expected in [
        "[Unit]",
        "[Service]",
        "[Install]",
        "Type=oneshot",
        "RemainAfterExit=yes",
        "WantedBy=default.target",
        "ExecStart=",
        "ExecStop=",
        "service",
        "hp",
        "start",
        "stop",
        "HOME=",
        "PATH=",
        "XDG_CONFIG_HOME=",
        "XDG_DATA_HOME=",
        "XDG_STATE_HOME=",
        "XDG_CACHE_HOME=",
    ] {
        assert!(unit.contains(expected), "Missing {expected}: {unit}");
    }
    for root in [
        home.to_path_buf(),
        home.join("config"),
        home.join("data"),
        home.join("state"),
        home.join("cache"),
    ] {
        assert!(
            unit.contains(root.to_str().unwrap()),
            "Missing root {}",
            root.display()
        );
    }
    assert!(!unit.contains("sensitive-test-sentinel"));
    assert!(!unit.contains("password-test-sentinel"));
    assert!(!unit.contains("OPENAI_API_KEY"));
    let calls = fs::read_to_string(home.join("fake-systemctl-calls")).unwrap();
    assert!(calls.contains("enable") && calls.contains("--now"));
    assert!(calls.contains(files[0].to_str().unwrap()));
    assert!(!calls.contains("--system"));
    assert!(!calls.contains("linger"));
}

#[cfg(target_os = "linux")]
#[test]
fn services_lists_runtime_and_autostart_without_starting_profiles() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    for name in ["hp", "work"] {
        assert!(invoke(home, &["create", name]).status.success());
    }
    let stopped = fake_command(home, &path, &["services"]).output().unwrap();
    assert!(stopped.status.success());
    let text = String::from_utf8(stopped.stdout).unwrap();
    assert!(
        text.contains("Profile") && text.contains("Service") && text.contains("Autostart"),
        "{text}"
    );
    assert!(
        text.contains("hp")
            && text.contains("work")
            && text.contains("stopped")
            && text.contains("disabled"),
        "{text}"
    );
    for name in ["hp", "work"] {
        assert!(!state(home, name).join("fake-calls").exists());
    }
    assert!(fake_command(home, &path, &["service", "hp", "start"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(
        fake_command(home, &path, &["service", "hp", "autostart", "enable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let live = fake_command(home, &path, &["services"]).output().unwrap();
    assert!(live.status.success());
    let text = String::from_utf8(live.stdout).unwrap();
    let hp = text.lines().find(|line| line.contains("hp")).unwrap();
    let work = text.lines().find(|line| line.contains("work")).unwrap();
    assert!(hp.contains("running") && hp.contains("enabled"), "{text}");
    assert!(
        work.contains("stopped") && work.contains("disabled"),
        "{text}"
    );
    assert!(!text.contains('\x1b'));
    assert!(!text.contains("password"));
    assert_eq!(
        fs::read_to_string(state(home, "hp").join("fake-starts"))
            .unwrap()
            .trim(),
        "1"
    );
    fs::write(state(home, "hp").join("fake-stale"), "").unwrap();
    let stale = fake_command(home, &path, &["services"]).output().unwrap();
    let text = String::from_utf8(stale.stdout).unwrap();
    let hp = text.lines().find(|line| line.contains("hp")).unwrap();
    assert!(
        !hp.contains("running"),
        "Stale registration must not be called running: {text}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn disabling_autostart_keeps_service_running_and_removal_cleans_both() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    fs::write(home.join("simulate-unit-callback"), "").unwrap();
    assert!(invoke(home, &["create", "hp"]).status.success());
    let enabled = fake_command(home, &path, &["service", "hp", "autostart", "enable"])
        .output()
        .unwrap();
    assert!(
        enabled.status.success(),
        "{}",
        String::from_utf8_lossy(&enabled.stderr)
    );
    assert!(state(home, "hp").join("opencode/service.json").exists());
    let disabled = fake_command(home, &path, &["service", "hp", "autostart", "disable"])
        .output()
        .unwrap();
    assert!(
        disabled.status.success(),
        "{}",
        String::from_utf8_lossy(&disabled.stderr)
    );
    assert!(state(home, "hp").join("opencode/service.json").exists());
    assert!(
        fake_command(home, &path, &["service", "hp", "autostart", "enable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let unit = unit_files(home, "hp").pop().unwrap();
    let removed = fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap();
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    assert!(!unit.exists());
    assert!(!config(home, "hp").exists());
    assert!(!state(home, "hp").exists());
    let calls = fs::read_to_string(home.join("fake-systemctl-calls")).unwrap();
    assert!(
        calls.lines().any(|line| line.starts_with("disable")),
        "{calls}"
    );
    assert!(
        calls.lines().any(|line| line.starts_with("stop")
            || (line.starts_with("disable") && line.contains("--now"))),
        "{calls}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn autostart_failures_are_not_reported_as_enabled_and_preserve_profiles() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    fs::write(home.join("fail-enable"), "").unwrap();
    let output = fake_command(home, &path, &["service", "hp", "autostart", "enable"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let listed = fake_command(home, &path, &["services"]).output().unwrap();
    let text = String::from_utf8(listed.stdout).unwrap();
    assert!(
        !text
            .lines()
            .any(|line| line.contains("hp") && line.contains("enabled")),
        "{text}"
    );
    fs::remove_file(home.join("fail-enable")).unwrap();
    assert!(
        fake_command(home, &path, &["service", "hp", "autostart", "enable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::write(home.join("fail-disable"), "").unwrap();
    assert!(!fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(config(home, "hp").exists());
    assert_eq!(unit_files(home, "hp").len(), 1);
    fs::remove_file(home.join("fail-disable")).unwrap();
    fs::write(home.join("manager-unavailable"), "").unwrap();
    let listed = fake_command(home, &path, &["services"]).output().unwrap();
    assert!(listed.status.success());
    let text = String::from_utf8(listed.stdout).unwrap();
    assert!(text.contains("unavailable"), "{text}");
    assert!(!fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(config(home, "hp").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn autostart_rejects_symlink_directories_and_missing_profiles() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    assert!(
        !fake_command(home, &path, &["service", "missing", "autostart", "enable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(invoke(home, &["create", "hp"]).status.success());
    let outside = home.join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, config(home, "hp").join("autostart")).unwrap();
    assert!(
        !fake_command(home, &path, &["service", "hp", "autostart", "enable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(fs::read_dir(outside).unwrap().next().is_none());
    assert!(!home.join("fake-systemctl-calls").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn autostart_unit_names_include_effective_roots_and_reenable_refreshes_flags() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    let args = ["service", "hp", "autostart", "enable"];
    assert!(fake_command(home, &path, &args)
        .env("OPENCODE_ENABLE_EXA", "0")
        .output()
        .unwrap()
        .status
        .success());
    let original = unit_files(home, "hp").pop().unwrap();
    assert!(fs::read_to_string(&original)
        .unwrap()
        .contains("OPENCODE_ENABLE_EXA=0"));
    assert!(fake_command(home, &path, &args)
        .env("OPENCODE_ENABLE_EXA", "1")
        .output()
        .unwrap()
        .status
        .success());
    assert!(fs::read_to_string(&original)
        .unwrap()
        .contains("OPENCODE_ENABLE_EXA=1"));
    for args in [
        vec!["create", "hp"],
        vec!["service", "hp", "autostart", "enable"],
    ] {
        let output = fake_command(home, &path, &args)
            .env("XDG_CONFIG_HOME", home.join("other-config"))
            .env("XDG_DATA_HOME", home.join("other-data"))
            .env("XDG_STATE_HOME", home.join("other-state"))
            .env("XDG_CACHE_HOME", home.join("other-cache"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let other_dir = home.join("other-config/opencode-profile/profiles/hp/autostart");
    let other = fs::read_dir(other_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "service"))
        .unwrap();
    assert_ne!(original.file_name(), other.file_name());
}

#[cfg(target_os = "linux")]
#[test]
fn autostart_escapes_paths_and_rejects_newlines() {
    let dir = TempDir::new().unwrap();
    let special_home = dir.path().join("home % $ \" path");
    fs::create_dir(&special_home).unwrap();
    let home = special_home.as_path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    let output = fake_command(home, &path, &["service", "hp", "autostart", "enable"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let file = unit_files(home, "hp").pop().unwrap();
    let contents = fs::read_to_string(&file).unwrap();
    assert!(contents.contains("home %% $ \\\" path"), "{contents}");
    let before = fs::read(&file).unwrap();
    let rejected = fake_command(home, &path, &["service", "hp", "autostart", "enable"])
        .env("PATH", format!("{path}\nmalformed-unit-injection"))
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert_eq!(fs::read(file).unwrap(), before);
}

#[cfg(target_os = "linux")]
#[test]
fn removing_disabled_inactive_autostart_and_incomplete_profiles_works() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let path = install_fake_opencode(home);
    install_fake_systemctl(home);
    assert!(invoke(home, &["create", "hp"]).status.success());
    assert!(
        fake_command(home, &path, &["service", "hp", "autostart", "enable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        fake_command(home, &path, &["service", "hp", "autostart", "disable"])
            .output()
            .unwrap()
            .status
            .success()
    );
    for entry in fs::read_dir(home.join("fake-systemd")).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_some_and(|ext| ext == "active") {
            fs::remove_file(file).unwrap();
        }
    }
    let removal = fake_command(home, &path, &["remove", "hp", "--yes"])
        .output()
        .unwrap();
    assert!(
        removal.status.success(),
        "{}",
        String::from_utf8_lossy(&removal.stderr)
    );
    fs::create_dir_all(data(home, "partial")).unwrap();
    assert!(fake_command(home, &path, &["remove", "partial", "--yes"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!data(home, "partial").exists());
}
