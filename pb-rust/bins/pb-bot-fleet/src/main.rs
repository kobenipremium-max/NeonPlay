mod fleet;
mod maps;
mod net;
mod provision;
mod sim;
mod weapons;

use fleet::FleetConfig;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Provision(PathBuf),
    Run,
}

fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let raw: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    if raw.len() <= 1 {
        return Err(
            "usage: pb-bot-fleet <staging-dir> | provision <staging-dir> | run".to_string(),
        );
    }

    match raw[1].as_str() {
        "-h" | "--help" | "help" => Ok(CliAction::Help),
        "run" => {
            if raw.len() > 2 {
                return Err(format!("unexpected argument after 'run': {}", raw[2]));
            }
            Ok(CliAction::Run)
        }
        "provision" => {
            if raw.len() < 3 || raw[2].trim().is_empty() {
                return Err("usage: pb-bot-fleet provision <staging-dir>".to_string());
            }
            if raw.len() > 3 {
                return Err(format!(
                    "unexpected argument after staging-dir: {}",
                    raw[3]
                ));
            }
            Ok(CliAction::Provision(PathBuf::from(&raw[2])))
        }
        arg if arg.starts_with('-') => Err(format!("unknown flag: {arg}")),
        dir => {
            if raw.len() > 2 {
                return Err(format!("unexpected argument: {}", raw[2]));
            }
            Ok(CliAction::Provision(PathBuf::from(dir)))
        }
    }
}

fn print_help() {
    println!(
        "pb-bot-fleet - Pure Rust Point Blank bot provisioner & live AI fleet\n\
         \n\
         USAGE:\n\
           pb-bot-fleet <staging-dir>            Provision channel-01..11.json & PostgreSQL DB\n\
           pb-bot-fleet provision <staging-dir>  Same as above (explicit subcommand)\n\
           pb-bot-fleet run                      Run the async AI bot fleet across configured channels\n\
         \n\
         ENVIRONMENT (for `run`):\n\
           PB_BOT_API / PB_FLEET_API             HTTP API origin (default: http://127.0.0.1:8080)\n\
           PB_BOT_WS / PB_FLEET_WS               WebSocket gateway URL (derived from API if unset)\n\
           PB_BOT_ASSETS / PB_FLEET_ASSETS       Assets origin (default: same as API)\n\
           PB_BOT_ASSETS_DIR / PB_FLEET_ASSETS_DIR Optional local assets directory\n\
           PB_BOT_MATCH_DATA / PB_MATCH_DATA     Optional matchData.json path\n\
           PB_BOT_STAGING_DIR / PB_FLEET_STAGING_DIR Directory holding channel-XX.json (default: bot-fleet)\n\
           PB_BOT_CHANNELS / PB_FLEET_CHANNELS   Comma/range channel list (default: 1..=11)\n\
           PB_BOT_TICK_HZ / PB_FLEET_TICK_HZ     Simulation tick rate in Hz (default: 30)\n\
           PB_BOT_CLIENT_VERSION                 Client version major.minor (default: 122.0)"
    );
}

#[tokio::main]
async fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let action = match parse_args(std::env::args()) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(1);
        }
    };

    match action {
        CliAction::Help => {
            print_help();
            ExitCode::SUCCESS
        }
        CliAction::Provision(dir) => {
            if let Err(err) = provision::run_provision(&dir).await {
                eprintln!("pb-bot-fleet provision failed: {err}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        CliAction::Run => {
            let cfg = FleetConfig::from_env();
            if let Err(err) = fleet::run_fleet(cfg).await {
                eprintln!("pb-bot-fleet run failed: {err}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_provision_and_run_modes() {
        assert_eq!(
            parse_args(["pb-bot-fleet", "staging/bots"]).unwrap(),
            CliAction::Provision(PathBuf::from("staging/bots"))
        );
        assert_eq!(
            parse_args(["pb-bot-fleet", "provision", "staging/bots"]).unwrap(),
            CliAction::Provision(PathBuf::from("staging/bots"))
        );
        assert_eq!(parse_args(["pb-bot-fleet", "run"]).unwrap(), CliAction::Run);
        assert_eq!(
            parse_args(["pb-bot-fleet", "--help"]).unwrap(),
            CliAction::Help
        );
        assert!(parse_args(["pb-bot-fleet"]).is_err());
        assert!(parse_args(["pb-bot-fleet", "provision"]).is_err());
        assert!(parse_args(["pb-bot-fleet", "--bogus"]).is_err());
    }
}
