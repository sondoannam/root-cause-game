//! `root-cause-ssh [--listen ADDR] [--host-key PATH] [--seed CODE] [--data DIR]`
//!
//! With `--data DIR` (or `--leaderboard DIR`, the same) the server keeps
//! each player's runs by their SSH key, and the daily board.

use std::net::SocketAddr;
use std::path::PathBuf;

use root_cause_core::cli::{Parsed, version_line};
use root_cause_ssh::{GameServer, config, load_or_create_host_key};
use russh::server::Server;

struct Args {
    listen: SocketAddr,
    host_key: PathBuf,
    seed: Option<u64>,
    data: Option<PathBuf>,
}

/// What `--help` prints.
const HELP: &str = "\
Root Cause over SSH: anyone with an SSH client plays in their terminal.

usage: root-cause-ssh [--listen ADDR] [--host-key PATH] [--seed CODE] [--data DIR]

  --listen ADDR     address to listen on (default 127.0.0.1:2222)
  --host-key PATH   the server's key, made on first start
                    (default .root-cause/ssh_host_ed25519_key)
  --seed CODE       start every run on this seed code
  --data DIR        keep each player's runs by SSH key, and the daily board
  -h, --help        print this and stop
  -V, --version     print the version and stop

Players connect with: ssh -p 2222 HOST";

fn parse(mut args: impl Iterator<Item = String>) -> Result<Parsed<Args>, String> {
    let mut out = Args {
        listen: SocketAddr::from(([127, 0, 0, 1], 2222)),
        host_key: PathBuf::from(".root-cause/ssh_host_ed25519_key"),
        seed: None,
        data: None,
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--listen" => out.listen = value()?.parse().map_err(|e| format!("--listen: {e}"))?,
            "--host-key" => out.host_key = PathBuf::from(value()?),
            "--data" | "--leaderboard" => out.data = Some(PathBuf::from(value()?)),
            "--seed" => {
                out.seed = Some(
                    root_cause_core::seed::parse(&value()?).map_err(|e| format!("--seed: {e}"))?,
                );
            }
            "-h" | "--help" => return Ok(Parsed::Print(HELP.into())),
            "-V" | "--version" => return Ok(Parsed::Print(version_line("root-cause-ssh"))),
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(Parsed::Run(out))
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = match parse(std::env::args().skip(1)) {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::Print(text)) => {
            println!("{text}");
            return Ok(());
        }
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    let key = load_or_create_host_key(&args.host_key)?;
    eprintln!(
        "Root Cause SSH server on {} (ssh -p {} {})",
        args.listen,
        args.listen.port(),
        args.listen.ip()
    );
    let mut server = GameServer::new(args.seed);
    if let Some(dir) = args.data {
        server = server.with_data(dir);
    }
    server.run_on_address(config(key), args.listen).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_list(list: &[&str]) -> Result<Parsed<Args>, String> {
        parse(list.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn help_and_version_print_and_stop() {
        for flag in ["-h", "--help"] {
            assert!(matches!(
                parse_list(&["--data", "d", flag]),
                Ok(Parsed::Print(text)) if text == HELP
            ));
        }
        for flag in ["-V", "--version"] {
            assert!(matches!(
                parse_list(&[flag]),
                Ok(Parsed::Print(text))
                    if text == format!("root-cause-ssh {}", env!("CARGO_PKG_VERSION"))
            ));
        }
        assert!(matches!(
            parse_list(&["--listen", "0.0.0.0:22"]),
            Ok(Parsed::Run(args)) if args.listen.port() == 22
        ));
        assert!(parse_list(&["--nope"]).is_err());
        insta::assert_snapshot!("help", HELP);
    }
}
