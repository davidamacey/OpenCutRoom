use std::path::PathBuf;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::Secret;

fn at(port: u16) -> DatabaseConfig {
    DatabaseConfig {
        host: "127.0.0.1".into(),
        port,
        name: "opencutroom".into(),
        user: "opencutroom".into(),
        password_file: PathBuf::new(),
        password: Secret::new("not to be shown".to_owned()),
    }
}

/// A server that answers every login with one error, in the protocol's own form
/// (<https://www.postgresql.org/docs/18/protocol-error-fields.html>).
async fn refusing(code: &'static str) -> DatabaseConfig {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut peer, _)) = listener.accept().await {
            let length = peer.read_u32().await.unwrap();
            let mut startup = vec![0; usize::try_from(length).unwrap() - 4];
            peer.read_exact(&mut startup).await.unwrap();
            let fields = format!("SFATAL\0VFATAL\0C{code}\0Mthe reason\0\0");
            let mut answer = vec![b'E'];
            answer.extend(u32::try_from(fields.len() + 4).unwrap().to_be_bytes());
            answer.extend(fields.as_bytes());
            peer.write_all(&answer).await.unwrap();
        }
    });
    at(port)
}

/// What the pool, and a session of its own, say of a database.
async fn asked(database: &DatabaseConfig) -> [Error; 2] {
    let pooled = Database::new(database, 1).unwrap().client().await.map(drop).unwrap_err();
    [pooled, Session::open(database, REQUEST).await.map(|_| ()).unwrap_err()]
}

#[tokio::test]
async fn a_database_that_is_down_is_busy() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    for error in asked(&at(port)).await {
        assert!(matches!(error, Error::Busy(_)), "{error:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_that_says_nothing_is_not_waited_for_long() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let start = tokio::time::Instant::now();
    for error in asked(&at(port)).await {
        assert!(matches!(error, Error::Busy(_)), "{error:?}");
    }
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[tokio::test]
async fn a_server_that_starts_stops_or_is_full_is_busy() {
    for code in ["57P03", "57P01", "57P02", "53300", "08006"] {
        for error in asked(&refusing(code).await).await {
            assert!(matches!(error, Error::Busy(_)), "{code}: {error:?}");
        }
    }
}

/// Waiting does not help here, and the log must say why.
#[tokio::test]
async fn a_refused_login_is_an_error_with_its_reason() {
    for error in asked(&refusing("28P01").await).await {
        assert!(matches!(error, Error::Postgres(_)), "{error:?}");
        assert!(error.to_string().contains("the reason"), "{error}");
    }
}

#[test]
fn a_session_has_its_limits_and_its_password_is_not_shown() {
    let config = session(&at(5432), REQUEST);
    let options = config.get_options().unwrap();
    for set in ["search_path=cutroom", "statement_timeout=15000", "lock_timeout=5000"] {
        assert!(options.contains(&format!("-c {set}")), "{options}");
    }
    assert_eq!(config.get_connect_timeout(), Some(&WAIT));
    let pool = Database::new(&at(5432), 1).unwrap();
    assert!(!format!("{config:?} {pool:?} {:?}", at(5432)).contains("not to be shown"));
}

#[cfg(feature = "postgres-tests")]
mod with_server {
    use super::*;
    use crate::postgres::testing::{database, end_sessions};

    const SOON: Duration = Duration::from_millis(300);
    const LONG: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn a_session_starts_in_its_schema_with_its_limits() {
        let database = Database::new(&database().await.unwrap(), 1).unwrap();
        let of = "SELECT string_agg(name || '=' || setting, ' ' ORDER BY name) FROM pg_settings WHERE name IN \
                  ('search_path', 'statement_timeout', 'lock_timeout', 'idle_in_transaction_session_timeout')";
        let set: String = database.row(of, &[]).await.unwrap().unwrap().try_get(0).unwrap();
        assert_eq!(
            set,
            "idle_in_transaction_session_timeout=30000 lock_timeout=5000 search_path=cutroom statement_timeout=15000"
        );
    }

    #[tokio::test]
    async fn a_full_pool_is_busy() {
        let database = Database::new(&database().await.unwrap(), 1).unwrap();
        let held = database.client().await.unwrap();
        tokio::time::pause();
        assert!(matches!(database.client().await, Err(Error::Busy(_))));
        tokio::time::resume();
        drop(held);
        drop(database.client().await.unwrap());
    }

    /// The pool drops the sessions the server ended, so the app goes on without a restart of its own.
    #[tokio::test]
    async fn work_goes_on_after_the_server_ended_every_session() {
        let config = database().await.unwrap();
        let database = Database::new(&config, 2).unwrap();
        let ask = || database.row("SELECT 1", &[]);
        ask().await.unwrap();
        end_sessions(&config).await.unwrap();
        let recovered = async {
            while let Err(error) = ask().await {
                assert!(matches!(error, Error::Busy(_)), "{error:?}");
            }
        };
        tokio::time::timeout(LONG, recovered).await.unwrap();
    }

    #[tokio::test]
    async fn a_second_server_is_refused_until_the_first_one_stops() {
        let config = database().await.unwrap();
        let first = hold_instance_lock(&config, SOON).await.unwrap();
        let refused = hold_instance_lock(&config, SOON).await.map(|_| ()).unwrap_err();
        assert!(matches!(refused, Error::Conflict(_)), "{refused:?}");
        drop(first);
        drop(hold_instance_lock(&config, LONG).await.unwrap());
    }

    #[tokio::test]
    async fn a_server_takes_its_lock_again_after_the_connection_dropped() {
        let config = database().await.unwrap();
        let (lost, _keeper) = hold_instance_lock(&config, LONG).await.unwrap();
        end_sessions(&config).await.unwrap();
        let taken_again = async {
            // A probe that finds the lock free gives it back at once.
            while hold_instance_lock(&config, SOON).await.is_ok() {
                tokio::time::sleep(SOON).await;
            }
        };
        tokio::time::timeout(LONG, taken_again).await.unwrap();
        assert!(!lost.is_cancelled());
    }

    #[tokio::test]
    async fn a_server_stops_when_another_one_took_the_lock() {
        let config = database().await.unwrap();
        let (lost, _keeper) = hold_instance_lock(&config, SOON).await.unwrap();
        let waiting = config.clone();
        let next = tokio::spawn(async move { hold_instance_lock(&waiting, LONG).await });
        let queued = async {
            let database = Database::new(&config, 1).unwrap();
            let waits = "SELECT 1 FROM pg_locks WHERE locktype = 'advisory' AND NOT granted \
                         AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
            while database.row(waits, &[]).await.unwrap().is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(LONG, queued).await.unwrap();
        // Only the holder's session ends; the server hands the lock to the one that waits.
        let holder = "SELECT pg_terminate_backend(pid) FROM pg_locks WHERE locktype = 'advisory' AND granted \
                      AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
        Database::new(&config, 1).unwrap().rows(holder, &[]).await.unwrap();
        let _next = next.await.unwrap().unwrap();
        tokio::time::timeout(LONG, lost.cancelled()).await.unwrap();
    }
}
