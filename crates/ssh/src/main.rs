//! `root-cause-ssh [--listen ADDR] [--host-key PATH] [--seed CODE] [--data DIR]`
//!
//! With `--data DIR` (or `--leaderboard DIR`, the same) the server keeps
//! each player's runs by their SSH key, and the daily board.

use std::net::SocketAddr;
use std::path::PathBuf;

use root_cause_ssh::{GameServer, config, load_or_create_host_key};
use russh::server::Server;

struct Args {
    listen: SocketAddr,
    host_key: PathBuf,
    seed: Option<u64>,
    data: Option<PathBuf>,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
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
            "-h" | "--help" => {
                return Err("usage: root-cause-ssh [--listen 127.0.0.1:2222] \
                            [--host-key PATH] [--seed CODE] [--data DIR]"
                    .into());
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(out)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = parse(std::env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("{message}");
        std::process::exit(2);
    });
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
