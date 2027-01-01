# opencode-profile

Rust CLI for isolated OpenCode profiles. It uses its own roots and never reads `opencode-multi` profiles.

## Installation

All installation methods build from source and require a working [Rust/Cargo toolchain](https://rustup.rs/) and the platform's native build tools. Git-based installation also requires Git. The script is a Cargo wrapper, not a prebuilt binary downloader.

Source: [pouralijan/opencode-profile](https://github.com/pouralijan/opencode-profile). The default branch is `dev`.

### One-line script (Bash)

```sh
curl -fsSL https://raw.githubusercontent.com/pouralijan/opencode-profile/dev/install.sh | bash -s -- https://github.com/pouralijan/opencode-profile.git
```

This requires `curl` and Bash in addition to Cargo and Git. Review the script before executing downloaded code. To download and inspect it first:

```sh
curl -fsSL https://raw.githubusercontent.com/pouralijan/opencode-profile/dev/install.sh -o install.sh
less install.sh
bash install.sh https://github.com/pouralijan/opencode-profile.git
```

### Cargo

Install directly from the repository:

```sh
cargo install --locked --git https://github.com/pouralijan/opencode-profile.git opencode-profile
```

Or, from a local checkout:

```sh
cargo install --locked --path .
```

Cargo installs binaries into `$CARGO_INSTALL_ROOT/bin`, or `$CARGO_HOME/bin` (default `~/.cargo/bin`). Ensure that directory is in `PATH`. For the default location on Bash/Zsh:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
opencode-profile --version
opencode-profile --help
```

Rerun the same installation command to update after source changes. To uninstall:

```sh
cargo uninstall opencode-profile
```

On Linux, disable any enabled autostart with `opencode-profile service NAME autostart disable`, then stop each running profile with `opencode-profile service NAME stop` before uninstalling. Removing the launcher does not stop services or disable startup units. Uninstalling leaves profile directories untouched. Use `opencode-profile remove NAME` beforehand only if you also want to delete that profile's config, data, state, and cache.

## Quick start

`run` and service management need an `opencode` executable in `PATH` with native `service` commands and authenticated `--server` attachment (verified with OpenCode v2.1.3). `exec` needs the program you invoke (for example, Bun for `bunx`). Creating, listing, showing, and cloning profiles do not require OpenCode. Removing a running profile requires OpenCode to stop its service safely.

```sh
opencode-profile create hp
opencode-profile list
opencode-profile services
opencode-profile auth
opencode-profile show hp
opencode-profile run hp -- auth login
opencode-profile run hp
```

## CLI usage

```text
opencode-profile <COMMAND>
```

| Command | Usage | Purpose |
| --- | --- | --- |
| `create` | `create NAME` | Create a fresh, independent profile |
| `list` | `list` | List profiles and directory readiness |
| `show` | `show NAME` | Show profile paths and readiness |
| `apps` | `apps NAME` | List profile application directories with sizes |
| `clean` | `clean NAME --data\|--cache\|--state\|--config APP [--yes]` | Remove selected application directories (dry-run without `--yes`) |
| `run` | `run NAME [-- OPENCODE_ARGS...]` | Start or reuse the profile's persistent service |
| `desktop` | `desktop NAME [--manual]` | Version-pinned private server setup, or assisted launch |
| `service` | `service NAME start\|status\|stop\|restart` | Manage a profile's service |
| `service … autostart` | `service NAME autostart enable\|disable\|status` | Manage Linux systemd user autostart |
| `services` | `services` | List runtime health and autostart status for all known profiles |
| `auth` | `auth` | Credential-free configured authentication overview (not provider validation) |
| `exec` | `exec NAME "COMMAND"` or `exec NAME -- PROGRAM ARG...` | Run a command in a profile environment |
| `env` | `env NAME list\|add KEY [VALUE]\|remove KEY` | Manage a profile's `.env` without listing values |
| `skills` | `skills NAME [ACTION [COLLECTION]]` | Show supported skills and manage profile installs |
| `clone` | `clone SOURCE DESTINATION` | Copy safe display/model preferences into a new profile |
| `remove` | `remove NAME [--yes]` | Delete all four profile directories |
| `doctor` | `doctor` | Show OpenCode's location, roots, and profile readiness |

```sh
opencode-profile --help
opencode-profile --version
opencode-profile help run
opencode-profile help auth
opencode-profile help exec
opencode-profile service hp --help
opencode-profile remove --help
```

Use `help COMMAND` to inspect launcher help unambiguously. Use `--` after the profile name when forwarding options to another program.

For every profile-scoped command, the profile name may come first: `opencode-profile hp create`, `opencode-profile hp show`, `opencode-profile hp apps`, `opencode-profile hp clean --data containers`, `opencode-profile hp run`, `opencode-profile hp desktop`, `opencode-profile hp service status`, `opencode-profile hp exec -- PROGRAM ARG...`, `opencode-profile hp env list`, `opencode-profile hp skills show`, `opencode-profile hp xdg-ignore add podman`, `opencode-profile hp clone work`, and `opencode-profile hp remove`. Names that match a top-level command still work with the canonical `COMMAND PROFILE` order. Global commands (`list`, `services`, `auth`, `doctor`, `help`) do not take a profile prefix.

Names must contain 1–64 ASCII letters, digits, hyphens, or underscores and start with a letter or digit. Paths are resolved from the invoking environment: `HOME` must be set and XDG homes must resolve to absolute paths.

`apps NAME` lists top-level application directories across the four profile roots with recursive sizes; it never follows symlinks. `clean NAME` selects explicit application directories per root, refuses symlinks and invalid names, and only prints what would be removed unless `--yes` is passed. Some tools (for example rootless Podman) leave files under subordinate UIDs that cannot be removed directly; run their own reset command (`podman system reset`) before cleaning their directory.

`create` always starts fresh and reads no existing configuration. `clone` copies only `$schema`, `theme`, `model`, and `small_model` string preferences from another `opencode-profile` profile. It does not copy plugins, commands, agents, other config keys, auth, data, or autostart units. Review and transfer any extra configuration yourself. `remove` disables and cleans up any owned autostart unit, then stops the profile's managed service before deleting config, data, state, and cache; failed cleanup, shutdown, or ownership checks preserve the profile directories. Without `--yes`, removal requires an interactive terminal and typing the profile name.

### Authentication overview

`opencode-profile auth` lists all profiles in sorted order, default OpenCode in
the invoking environment, and separate Desktop local/default and selected-server
rows. It uses OpenCode's `auth list --format json` interface, not auth/session
files. Only validated integration IDs, allowlisted methods (`key`, `oauth`,
`external`, `environment`), and configured/needs re-auth metadata are displayed.
Empty results mean **none configured**, not unauthenticated.

This intentionally starts or reuses each profile's owned, verified managed
service; those services remain running afterward. Default OpenCode uses the
invoking environment unchanged (overrides may affect its scope) and may start
its own native default service. Desktop rows are unavailable because no
supported overview interface is available; private Desktop state is not read.
Missing executables, child failures, unsupported/malformed JSON, and individual
profile failures yield generic unavailable rows while other scopes continue.
Partial unavailability still exits 0. Raw child output/errors, credential IDs,
labels, account names, environment variable names, status messages, URLs, and
credentials are never displayed. This does **not** validate credentials with
providers or claim live network authentication.

### Run OpenCode

```sh
opencode-profile run hp
opencode-profile run hp -- auth list
opencode-profile run hp -- models
opencode-profile run hp -- run --model example/model "hello world"
opencode-profile run hp -- debug paths db
```

Supported routes are the interactive root command; `run`, `mini`, `models`, `stats`, `api`, `reload`; `auth list|login|logout|export|import|switch`; `session list|delete|export|import`; and `debug paths`. Root options are restricted to the launcher's allowlist; unknown routes fail closed. The installed OpenCode version must support the selected route and its `--server` flag. `debug paths` and single-flag root help/version calls remain local and do not start services.

### Desktop launch

```sh
opencode-profile desktop hp
```

Requires both `opencode` (with native service support) and `opencode-desktop` in `PATH`.
By default, the experimental Linux Desktop **2.4.2** integration verifies the selected
launcher/archive, adds or updates the profile server, and hides the built-in server
in the profile-private store. Close Desktop first; existing stores are backed up.
Select the added server manually. See the version-pinned integration details below.

For unsupported builds or an already-open Desktop, use `opencode-profile desktop hp --manual`.
This starts or reuses the owned, verified profile service, prints its endpoint, and launches
Desktop with the profile environment. In Desktop, open **Settings > Servers > Add server**,
enter that endpoint and the password from the printed profile-state
`opencode/service.json` path, then **select the added server**. Treat that file as a secret.
The launcher never prints the password or passes it in Desktop's environment, arguments,
or URL; inherited `OPENCODE_PASSWORD` and `OPENCODE_SERVER_PASSWORD` are removed.

Manual mode is **assisted, not automatic attachment**. Desktop settings are separate from CLI
preferences, and the environment does not guarantee attachment or prevent Desktop from
using another/default server. Manual mode modifies no private Desktop settings. No arguments or
routing overrides are accepted. Startup or ownership failures prevent Desktop launch.
The command returns successfully as soon as Desktop is spawned, without waiting for its
exit status. Desktop's standard input, output, and error streams are disconnected, so its
logs do not appear in the terminal. On Unix it also starts in a separate process group;
this is not a full session detach. Closing Desktop leaves the profile service running.

### Persistent services

The first `run` starts a native OpenCode service bound to `127.0.0.1` on a port selected for that profile. Later clients attach to the same authenticated service; closing a client does **not** stop it. Other profiles have separate service registrations and ports, and multiple clients can use one profile. This avoids repeating service startup, but does not eliminate provider/network latency or all per-project initialization.

```sh
opencode-profile service hp start     # Optional: run starts it automatically
opencode-profile service hp status    # Does not start a stopped service
opencode-profile service hp restart
opencode-profile service hp stop
```

`stop` is a success when already stopped. `restart` and `stop` affect all clients using that profile. After a stop, a new `run` starts the service again. Lifecycle operations and removal are serialized by a profile-state lock; clients attach to a captured endpoint without discovery fallback, so a client racing with removal fails rather than resurrecting the service.

The service keeps the environment from its startup. Use the [profile's `.env`](#profile-environment-variables) to save settings. For variables not set there, restart with the desired environment:

```sh
OPENCODE_EXPERIMENTAL_BACKGROUND_SUBAGENTS=true OPENCODE_ENABLE_EXA=1 \
  opencode-profile service hp restart
opencode-profile run hp
```

Use `run NAME -- reload` for OpenCode's configuration reload where supported; it is not an environment reload. Ports are selected by briefly reserving an available loopback port before native startup. If another process claims it in between, startup fails closed rather than attaching to that process; the error explains safe port reallocation.

The launcher owns `service.json` in the profile config directory (`OPENCODE_CONFIG_DIR`); OpenCode adds its generated service password there. Root ownership is recorded in `opencode-profile-service.json` in both profile config and state directories. Native registration, also containing the authentication secret, stays at `opencode/service.json` in the profile state directory. Do not copy these files between profiles or share them. Launcher-created JSON metadata is owner-only on Unix. State-namespace lock files live outside removable profile directories at `$XDG_STATE_HOME/opencode-profile/service-locks/NAME.lock`.

Unmanaged native service metadata, altered settings, symlinked runtime metadata, and mismatched roots are refused rather than adopted. Keep all four XDG roots consistent across invocations. Existing profiles created by the old standalone launcher need no migration if they have no native service metadata. Never delete a live registration to bypass an ownership error; stop it through its original environment first.

### Autostart after login or reboot (Linux)

Install the launcher to a stable location first, such as with `cargo install --locked --path .`. Autostart requires a working **systemd user manager**, and never uses `sudo` or changes account settings automatically.

```sh
opencode-profile service hp autostart enable   # Enable and start now
opencode-profile service work autostart enable
opencode-profile services
opencode-profile service hp autostart status
opencode-profile service hp autostart disable  # Leave the running service alone
```

By default, user units start when your user manager starts, usually **at login**. To start them at boot without logging in, optionally enable lingering for your account:

```sh
loginctl enable-linger "$USER"
```

This is a separate account-level choice and may require administrator authorization. Boot startup also requires the launcher and profile storage to be accessible before login. No autostart is installed merely by creating or running a profile.

Each profile gets a private unit under its config directory at `autostart/opencode-profile-NAME-HASH.service`; the hash distinguishes the four effective XDG roots. The unit captures the launcher's absolute executable path, HOME, PATH, and the four base XDG homes. **API keys, provider tokens, service passwords, and arbitrary environment variables are not written into units.** The launcher reads the profile's `.env` when the service starts, including at autostart.

The non-secret boolean flags `OPENCODE_EXPERIMENTAL_BACKGROUND_SUBAGENTS` and `OPENCODE_ENABLE_EXA` can be captured explicitly when enabling:

```sh
OPENCODE_EXPERIMENTAL_BACKGROUND_SUBAGENTS=true OPENCODE_ENABLE_EXA=1 \
  opencode-profile service hp autostart enable
```

Re-enable to refresh the executable path, PATH, or those flags after changes; restart the native service to apply a changed startup environment. Modified/unowned unit files are rejected rather than overwritten. Removal stops an active unit and removes its enablement before deleting the profile; if the manager is unavailable, cleanup fails safely instead of leaving an enabled unit pointing to deleted data.

Autostart is a systemd oneshot start/stop action, **not continuous crash supervision**. A unit being enabled does not prove its native service is running. If you manually stop the service, use `service NAME start` to bring it back immediately.

### List all profile services

```sh
opencode-profile services
```

The table lists profiles in the current XDG roots, with independent **Service** (`running`, `stopped`, `unhealthy`, or `unknown`) and **Autostart** (`enabled`, `disabled`, or `unavailable`) columns. Runtime health is queried rather than inferred from registration-file existence. Listing never starts services or enables units, continues past unhealthy profiles, and never displays service credentials. Without a working systemd user manager, autostart is reported as unavailable.

### Output

`list`, `show`, `doctor`, and `services` display rounded tables with Unicode icons for fields and status. Success messages use `✓`; warnings use `⚠`. An empty `list` produces no output; empty `services` reports no profiles found. Output from `run` is forwarded unchanged.

In terminals, icons are green for success, yellow for warnings, and cyan for information; error labels are red. Redirected output, `TERM=dumb`, and a non-empty `NO_COLOR` disable color. These settings affect only the launcher, not forwarded OpenCode output.

### Run other commands in a profile

`exec NAME "COMMAND"` runs one command string through `sh -c` on Unix (`cmd.exe /C` elsewhere). With multiple arguments, `exec NAME -- PROGRAM ARG...` executes the program directly, preserving argument boundaries. Both forms require an existing profile, use the same profile environment and path checks as `run`, inherit the current working directory and standard streams, and return the child exit status.

A single program name also goes through the shell, even after `--`. Shell strings use the system shell, not your interactive shell's aliases or functions.

Use single quotes around shell strings when variables should expand inside the profile environment:

```sh
opencode-profile exec hp 'printf "%s\n" "$OPENCODE_CONFIG_DIR"'
opencode-profile exec hp -- bunx oh-my-opencode-slim@latest install --no-tui --background-subagents=no
OPENCODE_EXPERIMENTAL_BACKGROUND_SUBAGENTS=true OPENCODE_ENABLE_EXA=1 opencode-profile run hp
```

`exec` is an explicit escape hatch, **not a sandbox**: it does not validate commands, ensure a managed service, or enforce service attachment. Prefer `run` for OpenCode itself. Commands can still access your home, network, inherited credentials, and shell startup files; installers must honor the profile environment. For oh-my-opencode-slim, `--background-subagents=no` avoids editing shared shell startup files; supply the required flags on the service's first launch or restart it with those flags.

### Profile environment variables

```sh
opencode-profile env hp add OPENCODE_ENABLE_EXA 1
opencode-profile hp env add API_TOKEN < ~/.secrets/hp-token
opencode-profile env hp list
opencode-profile env hp remove API_TOKEN
opencode-profile service hp restart
```

`add` replaces an existing value. `list` prints names only, and `remove` is a no-op if the name isn't saved. Omit `VALUE` to read it from a pipe or file instead of putting a secret in shell history or process arguments. One final line ending is stripped from stdin. Use `""` for an explicit empty value.

The file is created on first `add` at `$XDG_CONFIG_HOME/opencode-profile/profiles/NAME/.env` (`~/.config` by default). It stores plaintext and must be owner-only on Unix (`chmod 600`). It accepts UTF-8 `KEY=value` lines, blank lines, and whole-line `#` comments. Unquoted and single-quoted values are literal; double quotes use JSON string escaping. The launcher never sources the file or expands `$VAR`. `clone` does not copy it.

Saved variables override inherited ones for OpenCode launches, Desktop, `exec`, and service startup (including autostart). Service status and stop, and the external skills installer, do not load the profile's `.env`. Removing a variable restores normal inheritance. Launcher-controlled variables such as `HOME`, `PATH`, the four XDG homes, and OpenCode profile and service routing variables are reserved. Edits do not restart an existing service: run `opencode-profile service NAME restart` to apply them there.

### Ignore profile XDG homes for specific tools

Some tools share system-wide data unnecessarily when they read the profile's `XDG_*` variables (for example Podman writing container storage under a profile's data directory). Add an optional profile settings file at `$OPENCODE_CONFIG_DIR/opencode-profile.json`:

```json
{
  "xdg_ignore": ["podman", "buildah"]
}
```

Listed tools run with the invoking environment's original `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, and `XDG_CACHE_HOME` instead of the profile ones (variables unset in the invoking environment stay unset). The launcher prepends per-profile shims under `$XDG_STATE_HOME/opencode-profile/profiles/NAME/xdg-ignore-bin` to `PATH`, so this applies both to direct `exec` calls and to shells and processes OpenCode spawns. Absolute-path invocations are not intercepted. Restart the profile service after changing `xdg_ignore` so its `PATH` includes the shims. Malformed JSON, invalid tool names, and symlinked settings or shim paths fail closed. This setting is Unix-only.

Show, add, or remove tools with the CLI (the profile may come first):

```bash
opencode-profile xdg-ignore hp
opencode-profile xdg-ignore hp show
opencode-profile hp xdg-ignore add podman buildah
opencode-profile hp xdg-ignore remove podman
```

The commands update `$OPENCODE_CONFIG_DIR/opencode-profile.json` and preserve other keys in that file.

### Manage profile-local skills

`opencode-profile skills NAME` shows the supported collections, **mattpocock**
and **RTK**, and whether each is installed for that profile. It doesn't install
anything. Use `install COLLECTION` to install one, `uninstall COLLECTION` to
remove it, or `show` to list the individual skills already present.

For remote collections, `opencode-profile skills NAME install COLLECTION` runs the official skills.sh installer
(`npx -y skills@latest add SOURCE -a opencode -g -y`) with a temporary home
inside the profile. `COLLECTION` is `OWNER` (meaning
source `OWNER/skills`, installed under `$OPENCODE_CONFIG_DIR/skills/OWNER`) or
`OWNER/REPO` (installed under `$OPENCODE_CONFIG_DIR/skills/OWNER/REPO`). The copied skill folders are moved into that profile skills source;
your shared `~/.agents/skills` is not touched. `skills NAME update COLLECTION`
safely re-adds a collection using the same installer. Remote installs and updates need Node.js
(`npx`) and network access.
An unmanaged destination is refused, except a directory that only groups managed
`OWNER/REPO` collections. An `OWNER` and its `OWNER/REPO` collections can coexist:
updating or removing either leaves the others alone, and an update with a path
collision is refused without replacing the installed collection.
`skills NAME uninstall COLLECTION` only removes a managed collection.
`skills NAME show` (or `list`)
lists profile-local skill directories containing `SKILL.md`, without following
symlinks. Showing and uninstalling work offline. `update` defaults to
`mattpocock` if no collection is given.
Action-first order (`skills ACTION NAME [COLLECTION]`) still works.

```sh
opencode-profile skills hp
opencode-profile skills hp install mattpocock
opencode-profile skills hp install RTK
opencode-profile skills hp install owner/repo
opencode-profile skills hp show
opencode-profile skills hp update mattpocock
opencode-profile skills hp uninstall mattpocock
```

For [RTK](https://github.com/rtk-ai/rtk), install the bundled skill with
`opencode-profile skills hp install RTK` (`rtk` and the GitHub URL also work).
Use `skills hp update rtk` to refresh it from the installed `opencode-profile`
version, or `skills hp uninstall RTK` to remove it. No Node.js or network access
is needed for these operations. Install the `rtk` binary separately and make sure
it's on the profile service's `PATH`. The skill teaches the agent when to use
`rtk`; it does not install a plugin or rewrite shell commands automatically.

## Profile paths and isolation

Profiles use `$XDG_CONFIG_HOME/opencode-profile/profiles/NAME` and `$XDG_DATA_HOME/opencode-profile/profiles/NAME`. State and cache use matching roots under `$XDG_STATE_HOME` and `$XDG_CACHE_HOME`. Defaults are `~/.config`, `~/.local/share`, `~/.local/state`, and `~/.cache`. Existing `opencode-multi` profiles are **not** detected, imported, or accessed automatically.

`run`, `desktop`, service management, and `exec` set these child environment variables:

| Variable | Value |
| --- | --- |
| `OPENCODE_PROFILE` | Profile name |
| `OPENCODE_CONFIG_DIR` | Profile config directory |
| `XDG_CONFIG_HOME` | Profile config directory + `/.xdg` |
| `XDG_DATA_HOME` | Profile data directory |
| `XDG_STATE_HOME` | Profile state directory |
| `XDG_CACHE_HOME` | Profile cache directory |

Each run sets `OPENCODE_CONFIG_DIR` to the new profile config directory. It sets `XDG_CONFIG_HOME` to `.../profiles/NAME/.xdg` so OpenCode CLI preferences live at `.xdg/opencode/cli.json`, not in the shared `$XDG_CONFIG_HOME/opencode/cli.json`. Existing global or profile-root `cli.json` is not imported. It also sets per-profile `XDG_STATE_HOME` and `XDG_CACHE_HOME` under `opencode-profile/profiles/NAME`. Run `opencode-profile run NAME -- auth list` to inspect authentication; the launcher never claims a profile is authenticated.

For managed routes, the launcher inserts its verified `--server URL` at the route's supported position and supplies the captured service password through the child's environment, never command-line arguments. Caller-selected `--server`, `--standalone`, and `--no-standalone` flags (including `=...` forms) are rejected. Startup and ownership failures abort the command with no global-service fallback. Remaining arguments and child exit status are preserved. OpenCode may still use global resources or external account services; profile isolation is not a filesystem, network, or environment sandbox.

Profile status means directories exist, **not** authenticated: OpenCode versions may store auth in `auth.json` or a database. Check authentication with OpenCode itself from the target profile. Project-local OpenCode config and inherited environment variables can override profile settings.

## Optional manual migration

For optional **manual config-only migration**, run `opencode-profile create NAME`, inspect your old `~/.config/opencode-multi/profiles/NAME/opencode.json`, then manually enter non-secret settings into `~/.config/opencode-profile/profiles/NAME/opencode.json`. Review each setting before transferring it; provider and plugin settings may embed tokens. Do **not** copy entire directories, credentials, `auth.json`, `cli.json`, databases, data, state, or cache. Authenticate separately within each new profile. `opencode-multi` 0.2.1 could store credentials under a shared data path; never copy those credentials into a new profile.

## Development and verification

### Code organization

- `src/main.rs`: parse arguments, report errors, and exit.
- `src/cli.rs`: command definitions and help text.
- `src/app.rs`: command dispatch and interactive removal confirmation.
- `src/app/app_dirs.rs`: profile app-directory discovery and safe cleanup.
- `src/profile.rs`: profile roots, validation, lifecycle, and safe clone settings.
- `src/profile_env.rs`: profile-local `.env` loading and updates.
- `src/process.rs`: OpenCode route validation, child environment policy, and execution.
- `src/service.rs`: service ownership, per-profile lifecycle locking, and authenticated client attachment.
- `src/autostart.rs`: owned systemd user units, safe environment capture, and autostart cleanup.
- `src/output.rs`: tables, icons, and terminal colors.

```sh
cargo fmt --check
cargo test
cargo check
# Focus on exec integration tests:
cargo test --test cli exec_
# Focus on persistent-service lifecycle tests:
cargo test --test cli service
# Focus on mocked systemd/autostart checks:
cargo test --test cli autostart_
```

Integration tests use temporary homes, fake OpenCode/systemctl executables, and local shell scripts; no provider account, real credentials, or live systemd user manager is needed. They cover help, tables, profile lifecycle, service reuse/separation, concurrent clients, safe removal, ownership failures, explicit attachment, autostart generation/cleanup/failures, and shell/direct `exec` behavior. Shell execution, fake services, and symlink tests are Unix-only; systemd tests are Linux-only.
# Experimental Desktop auto-add

`opencode-profile desktop NAME` defaults to an experimental,
private, version-pinned Linux Desktop **2.4.2** schema. `--manual` opts out;
`--experimental-auto-add` is a deprecated, hidden compatibility alias for the default.
The selected PATH launcher
must be the recognized shell wrapper invoking `electron44 /absolute/path/app.asar "$@"`.
The archive's package metadata is checked without launching Desktop; unsupported
versions/layouts fail before service startup. This check is not a security guarantee.

Only the profile-private Desktop userData directory is used:
`$XDG_CONFIG_HOME/opencode-profile/profiles/NAME/.xdg/ai.opencode.desktop`.
Close Desktop first. Singleton markers (including stale/dangling ones) are refused,
never deleted. The validated profile-private directory is tightened to 0700 before
writing credentials (not recursively, and never the shared store). Unsafe paths, unknown formats,
and simultaneous database/legacy seed are refused. Fresh stores receive a 0600
legacy seed; Desktop imports it into `drafts.sqlite`. Existing databases require
the external `sqlite3` executable on PATH. Only the verified 2.4.2 `state` schema is
supported. An online SQLite backup (including WAL content) is created before
mutation as `drafts.sqlite.backup-PID-N` inside the private store. Existing legacy
seeds are similarly backed up as `opencode.global.dat.backup-PID-N`.

The command adds the captured managed-service URL, or updates passwords on exact
URL matches and clears their obsolete `authToken`. It hides the built-in/default
server in this private store and unhides the captured HTTP server URL. Unrelated
hidden flags are preserved; a malformed hidden map is refused. Other server/settings fields
and rows are preserved. Old ports are not removed: ownership cannot be inferred.
Backups contain plaintext credentials and are owner-only. To restore, stop Desktop
and restore the backup using SQLite's restore facility (or the legacy seed backup);
do not copy a live database or leave stale WAL files. No shared store is read.

Manually select the added server; automatic selection and full isolation are
**not** guaranteed. Hiding the built-in server does not stop its sidecar backend.
Passwords are not printed or passed in Desktop argv/environment. The managed
service survives Desktop exit. A synchronous Desktop spawn failure preserves the
prepared store and backups for inspection/reopening.
Only `--manual` skips private settings updates and launcher/archive verification.
