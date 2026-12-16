use clap::{ArgAction, Args, Parser, Subcommand};
use gateway_core::RequestLogRetentionWindow;

#[derive(Debug, Parser)]
#[command(
    name = "gateway",
    about = "Oceans LLM gateway runtime and maintenance CLI"
)]
pub struct Cli {
    /// Main config file. Defaults to `./gateway.yaml`. The file must exist.
    #[arg(long, global = true, env = "GATEWAY_CONFIG")]
    pub config: Option<String>,

    /// Directory of config fragments that add `providers` and `models`. Read recursively.
    #[arg(long, global = true, env = "GATEWAY_CONFIG_DIR")]
    pub config_dir: Option<String>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(subcommand)]
    Config(ConfigCommand),
    Serve(ServeArgs),
    Migrate(MigrateArgs),
    PurgeRequestLogs(PurgeRequestLogsArgs),
    RecomputeAgentAnalysis(RecomputeAgentAnalysisArgs),
    /// Clear and rebuild Postgres observability rollup tables and watermarks (e.g. post-upgrade).
    RebuildObservabilityRollups,
    BootstrapAdmin,
    SeedConfig,
    SeedLocalDemo,
    /// Watch gateway traffic after a release; exit 1 when server errors rise.
    /// Needs no config file or database.
    RolloutGuard(RolloutGuardArgs),
}

#[derive(Debug, Clone, Copy, Subcommand)]
pub enum ConfigCommand {
    Validate,
    /// Print the merged config as loaded, before inferred defaults are applied. Credentials are
    /// redacted; identity data such as user emails is not.
    Render {
        /// Append a comment block naming the file that defined each provider and model.
        #[arg(long, action = ArgAction::SetTrue)]
        show_sources: bool,
    },
}

const DEFAULT_CONFIG_PATH: &str = "./gateway.yaml";

impl Cli {
    #[must_use]
    pub fn config_sources(&self) -> crate::config::ConfigSources {
        crate::config::ConfigSources {
            path: self.config.as_deref().unwrap_or(DEFAULT_CONFIG_PATH).into(),
            dir: self.config_dir.as_deref().map(Into::into),
        }
    }
}

#[derive(Debug, Clone, Args)]
pub struct ServeArgs {
    /// Listener port. Overrides the port in `server.bind` from the config file.
    #[arg(long, env = "PORT")]
    pub port: Option<u16>,

    /// Admin UI origin that `/admin*` requests are proxied to.
    #[arg(
        long,
        env = "ADMIN_UI_UPSTREAM",
        default_value = "http://localhost:3001"
    )]
    pub admin_ui_upstream: String,

    #[arg(
        long,
        env = "GATEWAY_RUN_MIGRATIONS",
        default_value_t = true,
        action = ArgAction::Set
    )]
    pub run_migrations: bool,

    #[arg(
        long = "bootstrap-admin",
        env = "GATEWAY_BOOTSTRAP_ADMIN",
        default_value_t = false,
        action = ArgAction::Set
    )]
    pub bootstrap_admin: bool,

    #[arg(
        long = "seed-config",
        env = "GATEWAY_SEED_CONFIG",
        default_value_t = true,
        action = ArgAction::Set
    )]
    pub seed_config: bool,
}

impl ServeArgs {
    /// Serve arguments for a bare `gateway` invocation: clap defaults plus env overrides.
    pub fn from_env() -> Self {
        #[derive(Parser)]
        struct Wrapper {
            #[command(flatten)]
            serve: ServeArgs,
        }
        Wrapper::parse_from(["gateway"]).serve
    }
}

#[derive(Debug, Clone, Args)]
pub struct MigrateArgs {
    #[arg(long, action = ArgAction::SetTrue)]
    pub check: bool,

    #[arg(long, action = ArgAction::SetTrue)]
    pub apply: bool,

    #[arg(long, action = ArgAction::SetTrue)]
    pub status: bool,
}

#[derive(Debug, Clone, Args)]
pub struct PurgeRequestLogsArgs {
    #[arg(long, value_parser = parse_request_log_retention_window)]
    pub retention: RequestLogRetentionWindow,

    #[arg(long, action = ArgAction::SetTrue)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Args)]
pub struct RecomputeAgentAnalysisArgs {
    #[arg(long, conflicts_with = "limit")]
    pub session_id: Option<String>,

    #[arg(
        long,
        default_value_t = 100,
        value_parser = clap::value_parser!(u32).range(1..=1_000)
    )]
    pub limit: u32,
}

#[derive(Debug, Clone, Args)]
pub struct RolloutGuardArgs {
    /// A management listener as `host:port`. A headless Service name
    /// resolves to every ready pod. Repeat for several.
    #[arg(long = "target", required = true)]
    pub targets: Vec<String>,

    /// How long to watch.
    #[arg(long, default_value_t = 300)]
    pub window_seconds: u64,

    /// How often to read the pods' counters.
    #[arg(long, default_value_t = 15)]
    pub interval_seconds: u64,

    /// Requests the window needs before any error rate can fail it.
    #[arg(long, default_value_t = 50)]
    pub min_requests: u64,

    /// Fails at or above this share of gateway-caused server errors.
    #[arg(long, default_value_t = 5.0)]
    pub max_gateway_error_percent: f64,

    /// Fails at or above this share of upstream-provider server errors.
    #[arg(long, default_value_t = 25.0)]
    pub max_upstream_error_percent: f64,
}

fn parse_request_log_retention_window(value: &str) -> Result<RequestLogRetentionWindow, String> {
    match value {
        "1d" => Ok(RequestLogRetentionWindow::OneDay),
        "3d" => Ok(RequestLogRetentionWindow::ThreeDays),
        "7d" => Ok(RequestLogRetentionWindow::SevenDays),
        _ => Err("expected one of: 1d, 3d, 7d".to_string()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrateAction {
    Check,
    Apply,
    Status,
}

impl MigrateArgs {
    pub fn action(&self) -> anyhow::Result<MigrateAction> {
        let selected = [self.check, self.apply, self.status]
            .into_iter()
            .filter(|value| *value)
            .count();

        if selected != 1 {
            anyhow::bail!("choose exactly one of --check, --apply, or --status");
        }

        if self.check {
            Ok(MigrateAction::Check)
        } else if self.apply {
            Ok(MigrateAction::Apply)
        } else {
            Ok(MigrateAction::Status)
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use gateway_core::RequestLogRetentionWindow;

    use super::{Cli, Command, ConfigCommand, MigrateAction};

    #[test]
    fn parses_config_validate_command() {
        let cli = Cli::parse_from(["gateway", "config", "validate"]);
        assert!(matches!(
            cli.command,
            Some(Command::Config(ConfigCommand::Validate))
        ));
    }

    #[test]
    fn serve_flags_accept_explicit_false_values() {
        let cli = Cli::parse_from([
            "gateway",
            "serve",
            "--run-migrations=false",
            "--bootstrap-admin=false",
            "--seed-config=false",
        ]);

        let Command::Serve(args) = cli.command.expect("command") else {
            panic!("expected serve command");
        };
        assert!(!args.run_migrations);
        assert!(!args.bootstrap_admin);
        assert!(!args.seed_config);
    }

    #[test]
    fn serve_disables_bootstrap_admin_by_default() {
        let cli = Cli::parse_from(["gateway", "serve"]);

        let Command::Serve(args) = cli.command.expect("command") else {
            panic!("expected serve command");
        };
        assert!(!args.bootstrap_admin);
    }

    #[test]
    fn migrate_flags_map_to_actions() {
        let cli = Cli::parse_from(["gateway", "migrate", "--status"]);
        let Command::Migrate(args) = cli.command.expect("command") else {
            panic!("expected migrate command");
        };
        assert_eq!(args.action().expect("action"), MigrateAction::Status);
    }

    #[test]
    fn parses_seed_local_demo_command() {
        let cli = Cli::parse_from(["gateway", "seed-local-demo"]);
        assert!(matches!(cli.command, Some(Command::SeedLocalDemo)));
    }

    #[test]
    fn parses_purge_request_logs_command() {
        let cli = Cli::parse_from([
            "gateway",
            "purge-request-logs",
            "--retention",
            "3d",
            "--dry-run",
        ]);
        let Command::PurgeRequestLogs(args) = cli.command.expect("command") else {
            panic!("expected purge-request-logs command");
        };
        assert_eq!(args.retention, RequestLogRetentionWindow::ThreeDays);
        assert!(args.dry_run);
    }

    #[test]
    fn rejects_unsupported_purge_retention() {
        let error = Cli::try_parse_from(["gateway", "purge-request-logs", "--retention", "14d"])
            .expect_err("retention should be rejected");

        assert!(error.to_string().contains("invalid value '14d'"));
    }

    #[test]
    fn parses_bounded_agent_analysis_recompute() {
        let cli = Cli::parse_from([
            "gateway",
            "recompute-agent-analysis",
            "--session-id",
            "00000000-0000-0000-0000-000000000001",
        ]);
        let Command::RecomputeAgentAnalysis(args) = cli.command.expect("command") else {
            panic!("expected recompute-agent-analysis command");
        };
        assert_eq!(
            args.session_id.as_deref(),
            Some("00000000-0000-0000-0000-000000000001")
        );
        assert_eq!(args.limit, 100);

        let error = Cli::try_parse_from(["gateway", "recompute-agent-analysis", "--limit", "1001"])
            .expect_err("limit should be bounded");
        assert!(error.to_string().contains("1001"));
    }
}
