use crate::db::{DbConnection, DbPool};
use anyhow::Context;
use diesel::{prelude::*, sql_types::BigInt};
use std::time::Duration;

const LOGIN_RETENTION_SECONDS: i64 = 30 * 24 * 60 * 60;
const RUN_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const BATCH_SIZE: usize = 1000;
const MAX_BATCHES: usize = 10;

pub fn migrate(conn: &mut DbConnection) -> QueryResult<()> {
    for sql in [
        "ALTER TABLE auth_sessions ADD INDEX idx_auth_session_expiry (expires_at)",
        "ALTER TABLE token_blacklist ADD INDEX idx_blacklist_expiry (expires_at)",
    ] {
        match diesel::sql_query(sql).execute(conn) {
            Ok(_) => (),
            Err(error) if error.to_string().contains("Duplicate key name") => (),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn cleanup(conn: &mut DbConnection, now: i64) -> anyhow::Result<[usize; 3]> {
    let mut deleted = [0; 3];
    for (index, (table, sql, cutoff)) in [
        (
            "login_records",
            "DELETE FROM login_records WHERE created_at < ? ORDER BY created_at, id LIMIT 1000",
            now.saturating_sub(LOGIN_RETENTION_SECONDS),
        ),
        (
            "auth_sessions",
            "DELETE FROM auth_sessions WHERE expires_at <= ? ORDER BY expires_at LIMIT 1000",
            now,
        ),
        (
            "token_blacklist",
            "DELETE FROM token_blacklist WHERE expires_at <= ? ORDER BY expires_at LIMIT 1000",
            now,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        // Each batch commits separately so a backlog cannot hold one long transaction.
        for _ in 0..MAX_BATCHES {
            let count = diesel::sql_query(sql)
                .bind::<BigInt, _>(cutoff)
                .execute(conn)
                .with_context(|| format!("cleanup {table}"))?;
            deleted[index] += count;
            if count < BATCH_SIZE {
                break;
            }
        }
    }
    Ok(deleted)
}

pub fn spawn(pool: DbPool) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(RUN_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            // The first tick runs at startup, including when no users log in.
            ticker.tick().await;
            let pool = pool.clone();
            let result = tokio::task::spawn_blocking(move || {
                let mut conn = pool
                    .get_timeout(Duration::from_secs(2))
                    .context("maintenance database connection")?;
                cleanup(&mut conn, chrono::Utc::now().timestamp())
            })
            .await;
            match result {
                Ok(Ok([logins, sessions, blacklist])) => log::info!(
                    "Database retention cleanup: login_records={logins}, expired_sessions={sessions}, expired_tokens={blacklist}; login retention=30 days"
                ),
                Ok(Err(error)) => log::warn!("Database retention cleanup failed; retry next cycle: {error:#}"),
                Err(error) => log::error!("Database retention worker failed: {error}"),
            }
        }
    });
}

#[cfg(test)]
#[path = "maintenance_tests.rs"]
mod tests;
