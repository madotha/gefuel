//! Command line entry: `gefuel` (serve), `gefuel healthcheck`,
//! `gefuel openapi` (prints the API document; needs no configuration) and
//! `gefuel admin ...` (break-glass commands; need only `DATABASE_URL`).

use std::process::ExitCode;

use gefuel::{config::Config, healthcheck, logging, web};

const USAGE: &str = "Usage: gefuel [serve | healthcheck | openapi | admin <command>]";

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        None | Some("serve") => run(Command::Serve).await,
        Some("healthcheck") => run(Command::Healthcheck).await,
        Some("admin") => gefuel::admin_cli::main(&args[2..]).await,
        Some("openapi") => {
            print!("{}", gefuel::api::openapi_json_text());
            ExitCode::SUCCESS
        }
        Some(_) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

enum Command {
    Serve,
    Healthcheck,
}

async fn run(command: Command) -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(problems) => {
            eprintln!("{problems}");
            return ExitCode::FAILURE;
        }
    };

    match command {
        Command::Healthcheck => match healthcheck::check(&config).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                eprintln!("unhealthy: {reason}");
                ExitCode::FAILURE
            }
        },
        Command::Serve => {
            logging::init(&config);
            config.log_sources();
            match web::serve(config).await {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    tracing::error!(%error, "server stopped with an error");
                    ExitCode::FAILURE
                }
            }
        }
    }
}
