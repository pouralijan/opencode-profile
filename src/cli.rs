use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    version,
    about = "Manage isolated OpenCode profiles and run commands in their environment",
    long_about = "Manage independent OpenCode config, data, state, and cache directories.\nUse run to reuse one persistent native service per profile; use service\nto manage its lifecycle and exec as an unmanaged escape hatch.\nNeither command is a filesystem or network sandbox.",
    after_help = "Examples:\n  opencode-profile create hp\n  opencode-profile run hp\n  opencode-profile hp run\n  opencode-profile hp skills show\n  opencode-profile run hp -- auth login\n  opencode-profile exec hp \"bunx oh-my-opencode-slim@latest install --no-tui --background-subagents=no\"\n\nA profile name may precede any profile-scoped command: create, show, apps,\nclean, run, desktop, service, exec, env, skills, xdg-ignore, clone, or remove.\nUse 'opencode-profile <COMMAND> --help' for command details."
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Action,
}

#[derive(Subcommand)]
pub(crate) enum Action {
    /// Create a fresh profile without importing config or credentials.
    #[command(
        after_help = "Example: opencode-profile create hp\nNames: 1-64 ASCII letters, digits, hyphens or underscores; start with a letter or digit."
    )]
    Create {
        /// New profile name.
        name: String,
    },
    /// List profiles and directory readiness (authentication is not checked).
    List,
    /// List runtime service health and reboot autostart independently.
    Services,
    /// Show configured authentication metadata, never credentials (not provider validation).
    #[command(
        long_about = "Show credential-free authentication metadata for every profile, the default\nOpenCode invoking environment, and separate Desktop scopes.\nStarts or reuses managed profile services; default OpenCode may start its own\nnative service. Environment overrides affect the default scope.\nUnavailable rows do not fail the command. No provider credentials are validated.\nDesktop has no supported authentication overview interface."
    )]
    Auth,
    /// Show a profile's paths and directory readiness.
    Show {
        /// Existing profile name.
        name: String,
    },
    /// List top-level application directories inside a profile's roots with sizes.
    Apps {
        /// Existing profile name.
        name: String,
    },
    /// Remove selected application directories from a profile (dry-run without --yes).
    #[command(
        long_about = "List what would be removed by default; pass --yes to delete. Select at\nleast one application with --data, --cache, --state, or --config. Only direct\nnon-symlink application directories inside existing non-symlink profile roots\nare removed.",
        after_help = "Examples:\n  opencode-profile apps hp\n  opencode-profile clean hp --data containers\n  opencode-profile clean hp --data containers --cache opencode --yes"
    )]
    Clean {
        /// Existing profile name.
        name: String,
        /// Application directory under the profile data root (repeatable).
        #[arg(long = "data", value_name = "APP")]
        data: Vec<String>,
        /// Application directory under the profile cache root (repeatable).
        #[arg(long = "cache", value_name = "APP")]
        cache: Vec<String>,
        /// Application directory under the profile state root (repeatable).
        #[arg(long = "state", value_name = "APP")]
        state: Vec<String>,
        /// Application directory under the profile config root (repeatable).
        #[arg(long = "config", value_name = "APP")]
        config: Vec<String>,
        /// Delete instead of only listing what would be removed.
        #[arg(long)]
        yes: bool,
    },
    /// Launch OpenCode using a profile's persistent native service.
    #[command(
        long_about = "Launch OpenCode with profile-specific config, data, state, and cache.\nSupported routes attach explicitly to the verified persistent profile service\nURL; the launcher supplies endpoint and authentication, without discovery\nor fallback. Debug paths and a single root help/version flag remain local.\nUnknown routes and caller-supplied server/standalone flags are rejected.\nRestart the service to apply changes to its startup environment.",
        after_help = "Examples:\n  opencode-profile run hp\n  opencode-profile run hp -- auth login\n  opencode-profile run hp -- auth list\n  opencode-profile run hp -- run --model example/model \"hello world\"\n  opencode-profile run hp -- debug paths db\n\nUse '--' after the profile name to forward OpenCode options, including --help."
    )]
    Run {
        /// Existing profile name.
        name: String,
        /// OpenCode arguments; omit to launch the interactive TUI.
        #[arg(
            value_name = "OPENCODE_ARGS",
            trailing_var_arg = true,
            allow_hyphen_values = true
        )]
        args: Vec<String>,
    },
    /// Launch Desktop with version-pinned private server setup.
    #[command(
        long_about = "By default, use experimental, version-pinned Linux Desktop 2.4.2 private-schema\nupdates. The selected launcher and archive are verified before service startup.\nClose Desktop first. Fresh stores are seeded; existing stores are backed up before\nupdates. Existing databases require sqlite3 on PATH. The profile-private directory\nis tightened to 0700; the plaintext service password is stored owner-only.\nThe built-in/default server is hidden and the profile HTTP server is unhidden;\nunrelated settings and servers are preserved. Hiding does not stop the sidecar\nbackend. Select the added server manually; automatic selection and full isolation\nare not guaranteed.\n\n--manual uses assisted launch without private settings updates or version checks,\nfor unsupported builds or an already-open Desktop. In Desktop, open\nSettings > Servers > Add server, enter the endpoint and password from the printed\nstate-file path, then select the server. Environment does not guarantee attachment.\nNo password is printed or passed to Desktop in either mode.",
        after_help = "Example: opencode-profile desktop hp\nNo Desktop arguments or routing overrides are accepted."
    )]
    Desktop {
        /// Existing profile name.
        name: String,
        /// Assisted launch only, without private store updates or version checks.
        #[arg(long)]
        manual: bool,
        /// Deprecated compatibility alias for the default behavior.
        #[arg(long, hide = true, conflicts_with = "manual")]
        experimental_auto_add: bool,
    },
    /// Manage the profile's persistent native OpenCode service.
    #[command(
        after_help = "The service survives client exit. Restart to apply startup environment changes.\nExample: opencode-profile service hp restart"
    )]
    Service {
        name: String,
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Execute a shell command or program with this profile's environment (not a sandbox).
    #[command(
        long_about = "Execute a command with the same profile environment and path checks as run.\nOne argument runs through sh -c on Unix (cmd.exe /C elsewhere). Multiple\narguments execute the program directly. Inherits the working directory and\nstandard streams, and returns the child exit status.\n\nThis is an escape hatch: no OpenCode route validation or managed service\nlifecycle. Programs may access shared services, home files, and credentials.\nUse run for OpenCode itself.",
        after_help = "Examples:\n  opencode-profile exec hp \"bunx oh-my-opencode-slim@latest install --no-tui --background-subagents=no\"\n  opencode-profile exec hp -- bunx oh-my-opencode-slim@latest install --no-tui --background-subagents=no\n  opencode-profile exec hp 'printf \"%s\\n\" \"$OPENCODE_CONFIG_DIR\"'\n\nSingle-quote shell strings to expand variables inside the profile environment.\nA single program name still uses the shell; '--' does not change that rule."
    )]
    Exec {
        /// Existing profile name.
        name: String,
        /// One argument runs through the system shell; multiple arguments execute directly.
        #[arg(
            value_name = "COMMAND",
            required = true,
            trailing_var_arg = true,
            allow_hyphen_values = true
        )]
        args: Vec<String>,
    },
    /// Manage variables in the profile's .env file.
    #[command(
        after_help = "Examples:\n  opencode-profile env hp list\n  opencode-profile hp env add OPENCODE_ENABLE_EXA 1\n  opencode-profile env hp add API_TOKEN < /path/to/private/token\n  opencode-profile hp env remove API_TOKEN\n\nList prints names only. Restart the profile service to pick up .env changes."
    )]
    Env {
        /// Existing profile name.
        name: String,
        #[command(subcommand)]
        action: EnvAction,
    },
    /// Manage profile-local skills.
    #[command(
        long_about = "Manage profile-local skills. Pass only PROFILE to see the supported\ncollections (mattpocock and RTK) and their installation status. Use show\nto list individual installed skills. Install and uninstall take a collection\nname. Remote OWNER and OWNER/REPO collections need Node.js (npx) and\nnetwork access to install or update. RTK is bundled and installs offline.",
        after_help = "Examples:\n  opencode-profile skills hp\n  opencode-profile skills hp install mattpocock\n  opencode-profile skills hp install RTK\n  opencode-profile skills hp show\n  opencode-profile skills hp update mattpocock\n  opencode-profile skills hp uninstall RTK\n\nAction-first order (skills ACTION PROFILE [COLLECTION]) is also accepted."
    )]
    Skills {
        /// PROFILE ACTION [COLLECTION]; e.g. hp add mattpocock or hp show.
        #[arg(
            value_name = "SKILLS_ARGS",
            required = true,
            num_args = 1..,
            trailing_var_arg = true,
            allow_hyphen_values = true
        )]
        args: Vec<String>,
    },
    /// Show or change tools that ignore profile XDG homes.
    #[command(
        long_about = "Show or change the profile's xdg_ignore list. Listed executables keep the\ninvoking environment's XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_STATE_HOME, and\nXDG_CACHE_HOME instead of the profile-owned directories.\nRestart the profile service after changing the list so its PATH includes the shims.",
        after_help = "Examples:\n  opencode-profile xdg-ignore hp\n  opencode-profile hp xdg-ignore add podman buildah\n  opencode-profile hp xdg-ignore remove podman\n  opencode-profile hp xdg-ignore show"
    )]
    XdgIgnore {
        /// Existing profile name.
        name: String,
        /// Action; omitted means show.
        #[command(subcommand)]
        action: Option<XdgIgnoreAction>,
    },
    /// Create a new profile with only safe display/model preferences from another.
    #[command(
        after_help = "Copies only string theme, model, and small_model settings with the default schema.\nPlugins, provider settings, credentials, and data are not copied.\n\nExample: opencode-profile clone hp work"
    )]
    Clone {
        /// Existing profile to read safe preferences from.
        source: String,
        /// New profile name (must not already exist).
        destination: String,
    },
    /// Delete a profile's config, data, state, and cache directories.
    #[command(
        after_help = "Without --yes, requires an interactive terminal and typing the profile name.\n\nExample: opencode-profile remove work --yes"
    )]
    Remove {
        /// Profile to permanently delete.
        name: String,
        /// Skip interactive confirmation (required in scripts).
        #[arg(long)]
        yes: bool,
    },
    /// Show OpenCode's location, profile roots, and readiness (not authentication).
    Doctor,
}

#[derive(Subcommand)]
pub(crate) enum EnvAction {
    /// List saved variable names without showing their values.
    List,
    /// Add or replace a variable.
    Add {
        key: String,
        /// Omit to read a UTF-8 value from redirected or piped stdin.
        #[arg(allow_hyphen_values = true)]
        value: Option<String>,
    },
    /// Remove a saved variable.
    Remove { key: String },
}

#[derive(Subcommand)]
pub(crate) enum XdgIgnoreAction {
    /// Show tools that ignore profile XDG homes.
    Show,
    /// Add executable names to the ignored list.
    Add {
        /// Executable names to add.
        #[arg(required = true, value_name = "TOOL")]
        tools: Vec<String>,
    },
    /// Remove executable names from the ignored list.
    Remove {
        /// Executable names to remove.
        #[arg(required = true, value_name = "TOOL")]
        tools: Vec<String>,
    },
}

#[derive(Clone, Copy, Subcommand)]
pub(crate) enum ServiceAction {
    /// Manage Linux systemd user autostart (does not configure lingering).
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },
    /// Start or reuse the profile service.
    Start,
    /// Report status without starting a stopped service.
    Status,
    /// Stop the profile service (already stopped is a success).
    Stop,
    /// Stop then start, applying the current startup environment.
    Restart,
}

#[derive(Clone, Copy, Subcommand)]
pub(crate) enum AutostartAction {
    /// Enable and start the user unit.
    Enable,
    /// Disable future starts without stopping the running service.
    Disable,
    /// Query the user manager without starting anything.
    Status,
}
