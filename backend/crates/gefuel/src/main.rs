//! Command line entry: `gefuel` (serve), `gefuel healthcheck` and
//! `gefuel openapi` (prints the API document; needs no configuration).

use std::process::ExitCode;

use gefuel::{config::Config, healthcheck, logging, web};

const USAGE: &str = "Usage: gefuel [serve | healthcheck | openapi]";

#[tokio::main]
async fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        None | Some("serve") => run(Command::Serve).await,
        Some("healthcheck") => run(Command::Healthcheck).await,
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
