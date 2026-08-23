use anyhow::Result;
use std::{collections::VecDeque, sync::Mutex};

use rusqlite::Connection;

use crate::{
    message::{HistoryPoint, LatencyPoint, MonitorResult, StatusKind},
    snapshot::MonitorState,
};

pub struct Database {
    connection: Mutex<Connection>,
}

pub trait Persistence: Send + Sync {
    fn persist(
        &self,
        monitor_id: u32,
        time: i64,
        db_limit: usize,
        result: &MonitorResult,
    ) -> Result<()>;

    fn load_state(
        &self,
        monitor_id: u32,
        name: &str,
        history_limit: usize,
    ) -> Result<Option<MonitorState>>;
}

impl Persistence for Database {
    fn load_state(
        &self,
        monitor_id: u32,
        name: &str,
        history_limit: usize,
    ) -> Result<Option<MonitorState>> {
        let connection = self.connection.lock().unwrap();

        let mut statement = connection.prepare(
            r#"
            SELECT time, status, latency
            FROM monitor_results
            WHERE monitor_id = ?1
            ORDER BY id DESC
            LIMIT ?2
            "#,
        )?;

        let mut rows = statement.query(rusqlite::params![monitor_id, history_limit as i64])?;

        let mut status_history = VecDeque::new();
        let mut latency_history = VecDeque::new();
        let mut latest_status = None;

        while let Some(row) = rows.next()? {
            let timestamp: i64 = row.get(0)?;
            let status_value: i64 = row.get(1)?;
            let latency: Option<i64> = row.get(2)?;

            let status = StatusKind::from_i64(status_value).ok_or_else(|| {
                anyhow::anyhow!("invalid status {status_value} for monitor '{name}'")
            })?;

            if latest_status.is_none() {
                latest_status = Some(status);
            }

            let time = chrono::DateTime::from_timestamp_millis(timestamp)
                .ok_or_else(|| {
                    anyhow::anyhow!("invalid timestamp {timestamp} for monitor '{name}'")
                })?
                .to_rfc3339();

            match latency {
                Some(value) => {
                    latency_history.push_front(LatencyPoint {
                        time,
                        value: value.try_into()?,
                    });
                }

                None => {
                    status_history.push_front(HistoryPoint { time, status });
                }
            }
        }

        let Some(status) = latest_status else {
            return Ok(None);
        };

        if !latency_history.is_empty() {
            Ok(Some(MonitorState::Latency {
                status,
                latency: latency_history,
            }))
        } else {
            Ok(Some(MonitorState::Status {
                status,
                history: status_history,
            }))
        }
    }

    fn persist(
        &self,
        monitor_id: u32,
        time: i64,
        db_limit: usize,
        result: &MonitorResult,
    ) -> Result<()> {
        let connection = self.connection.lock().unwrap();

        match result {
            MonitorResult::Status(status) => {
                connection.execute(
                    r#"
                    INSERT INTO monitor_results
                        (monitor_id, time, status, latency)
                    VALUES (?1, ?2, ?3, NULL)
                    "#,
                    rusqlite::params![monitor_id, time, *status as i64,],
                )?;
            }

            MonitorResult::Latency { status, value } => {
                connection.execute(
                    r#"
                    INSERT INTO monitor_results
                        (monitor_id, time, status, latency)
                    VALUES (?1, ?2, ?3, ?4)
                    "#,
                    rusqlite::params![monitor_id, time, *status as i64, *value as i64,],
                )?;
            }
        }

        connection.execute(
            r#"
            DELETE FROM monitor_results
            WHERE monitor_id = ?1
              AND id NOT IN (
                  SELECT id
                  FROM monitor_results
                  WHERE monitor_id = ?1
                  ORDER BY id DESC
                  LIMIT ?2
              )
            "#,
            rusqlite::params![monitor_id, db_limit as i64],
        )?;

        Ok(())
    }
}

pub fn open(path: String) -> Result<Database> {
    let connection = Connection::open(path)?;

    connection.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS monitor_results (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            monitor_id INTEGER NOT NULL,
            time INTEGER NOT NULL,
            status INTEGER NOT NULL,
            latency INTEGER
        );

        CREATE INDEX IF NOT EXISTS monitor_results_monitor_id_id
        ON monitor_results(monitor_id, id);
        "#,
    )?;

    Ok(Database {
        connection: Mutex::new(connection),
    })
}
