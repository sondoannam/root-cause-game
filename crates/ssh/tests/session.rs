//! End to end over a real SSH connection on loopback: connect without an
//! account, pick a role, get the game, move, quit.

use std::sync::Arc;
use std::time::Duration;

use root_cause_ssh::{GameServer, config};
use russh::keys::{Algorithm, PrivateKey, PublicKeyOrCertificate};
use russh::server::Server;
use russh::{ChannelMsg, client};
use tokio::net::TcpListener;
use tokio::time::timeout;

struct TrustAll;

impl client::Handler for TrustAll {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// Collects channel output until `until` returns true or the wait times out.
async fn read_until(
    channel: &mut russh::Channel<client::Msg>,
    screen: &mut Vec<u8>,
    until: impl Fn(&str) -> bool,
) -> bool {
    loop {
        match timeout(Duration::from_secs(5), channel.wait()).await {
            Ok(Some(ChannelMsg::Data { data })) => {
                screen.extend_from_slice(&data);
                if until(&String::from_utf8_lossy(screen)) {
                    return true;
                }
            }
            Ok(Some(msg @ (ChannelMsg::Close | ChannelMsg::Eof))) => {
                eprintln!(
                    "channel ended with {msg:?}; got {:?}",
                    String::from_utf8_lossy(screen)
                );
                return false;
            }
            Ok(None) => {
                eprintln!("channel dropped; got {:?}", String::from_utf8_lossy(screen));
                return false;
            }
            Err(_) => {
                eprintln!("timed out; got {:?}", String::from_utf8_lossy(screen));
                return false;
            }
            Ok(Some(other)) => eprintln!("ignoring {other:?}"),
        }
    }
}

#[tokio::test]
async fn play_over_ssh() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let mut server = GameServer::new(Some(42));
    tokio::spawn(async move { server.run_on_socket(config(key), &listener).await });

    let mut session = client::connect(Arc::new(client::Config::default()), addr, TrustAll)
        .await
        .unwrap();
    assert!(
        !session.authenticate_none("player").await.unwrap().success(),
        "none is turned down, so that a client with a key offers it"
    );
    assert!(
        matches!(
            session
                .authenticate_keyboard_interactive_start("player", None)
                .await
                .unwrap(),
            client::KeyboardInteractiveAuthResponse::Success
        ),
        "anyone may play, with nothing to type"
    );
    let mut channel = session.channel_open_session().await.unwrap();
    channel
        .request_pty(true, "xterm-256color", 80, 24, 0, 0, &[])
        .await
        .unwrap();
    channel.request_shell(true).await.unwrap();

    let mut screen = Vec::new();
    // The title screen first; n starts a run.
    assert!(
        read_until(&mut channel, &mut screen, |s| s.contains("New run")).await,
        "the title screen over SSH"
    );
    channel.data_bytes(&b"n"[..]).await.unwrap();
    // Every run starts by picking a role; 2 is Backend.
    assert!(
        read_until(&mut channel, &mut screen, |s| s.contains("Who are you")).await,
        "the role picker over SSH"
    );
    // A seed code typed in the picker (feature p5-seeds), with a slip
    // taken back by Backspace (DEL, as most terminals send it).
    channel.data_bytes(&b"skq3m-7xtx\x7fa\r"[..]).await.unwrap();
    assert!(
        read_until(&mut channel, &mut screen, |s| s
            .contains("Seed set: KQ3M-7XTA"))
        .await,
        "a typed seed code over SSH"
    );
    channel.data_bytes(&b"2"[..]).await.unwrap();
    // A new guest is offered staging first (feature p6-staging); s skips
    // straight to depth 1.
    assert!(
        read_until(&mut channel, &mut screen, |s| s.contains("skips to depth")).await,
        "staging offered over SSH"
    );
    channel.data_bytes(&b"s"[..]).await.unwrap();
    assert!(
        // The map: the player's `@`, or on the close-up its pixels.
        read_until(&mut channel, &mut screen, |s| s.contains("turn 0")
            && (s.contains('@') || s.contains('▀'))
            && s.contains("Retry"))
        .await
    );

    assert!(
        screen.windows(8).any(|w| w == b"\x1b[?1003h"),
        "the server asks for mouse reports"
    );

    // Look mode shows what is under the cursor.
    screen.clear();
    channel.data_bytes(&b";"[..]).await.unwrap();
    assert!(
        read_until(&mut channel, &mut screen, |s| s.contains('»')).await,
        "look mode over SSH"
    );
    channel.data_bytes(&b"\x1b"[..]).await.unwrap();

    screen.clear();
    channel.data_bytes(&b"l"[..]).await.unwrap();
    // Ratatui sends only changed cells; the turn counter cell changes to 1.
    assert!(
        read_until(&mut channel, &mut screen, |s| s.contains('1')).await,
        "a frame follows a key"
    );

    channel.data_bytes(&b"q"[..]).await.unwrap();
    let mut closed = false;
    while let Ok(Some(msg)) = timeout(Duration::from_secs(5), channel.wait()).await {
        match msg {
            ChannelMsg::ExitStatus { exit_status } => assert_eq!(exit_status, 0),
            ChannelMsg::Close => {
                closed = true;
                break;
            }
            _ => {}
        }
    }
    assert!(closed, "q closes the session");
}

/// Feature p5-history: a player who connects with a key finds their runs
/// again; the server keeps them under the key's fingerprint.
#[tokio::test]
async fn a_key_brings_your_runs_back() {
    let dir = std::env::temp_dir().join(format!("rc-ssh-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let player = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let file = dir
        .join("players")
        .join(root_cause_ssh::player_id(player.public_key()))
        .join("history.jsonl");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        concat!(
            r#"{"date":1766400000,"seed":"KQ3M-7XTA","role":"SRE","severity":"SEV4","#,
            r#""won":false,"depth":3,"killer":"a Race Condition","turns":412,"#,
            r#""score":3500,"replay":"root-cause replay 1\nrules 11\nseed KQ3M-7XTA\nactions\nw\n"}"#,
            "\n"
        ),
    )
    .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let mut server = GameServer::new(Some(42)).with_data(dir.clone());
    tokio::spawn(async move { server.run_on_socket(config(key), &listener).await });
    let mut session = client::connect(Arc::new(client::Config::default()), addr, TrustAll)
        .await
        .unwrap();
    let auth = session
        .authenticate_publickey(
            "player",
            russh::keys::PrivateKeyWithHashAlg::new(Arc::new(player), None),
        )
        .await
        .unwrap();
    assert!(auth.success(), "a key is welcome");
    let mut channel = session.channel_open_session().await.unwrap();
    channel
        .request_pty(true, "xterm-256color", 80, 24, 0, 0, &[])
        .await
        .unwrap();
    channel.request_shell(true).await.unwrap();
    let mut screen = Vec::new();
    assert!(read_until(&mut channel, &mut screen, |s| s.contains("History")).await);
    channel.data_bytes(&b"h"[..]).await.unwrap();
    assert!(
        read_until(&mut channel, &mut screen, |s| s.contains("KQ3M-7XTA")).await,
        "the run kept for this key"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
