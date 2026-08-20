use anyhow::Result;
use chrono::Local;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};
use tokio::{
    sync::{RwLock, watch},
    time,
    time::Duration,
};

use crate::{
    config::Config,
    message::{HistoryPoint, LatencyPoint, MonitorResult, Status, StatusKind},
    monitor_impl::{build_monitor, monitor_info},
};

pub type MonitorFuture = Pin<Box<dyn Future<Output = Result<MonitorResult>> + Send>>;

pub trait Monitor: Send + Sync {
    fn pull(&self) -> MonitorFuture;
}

pub struct MonitorStore {
    entries: Vec<MonitorEntry>,
    states: RwLock<HashMap<u32, MonitorState>>,
    updates: watch::Sender<u64>,
    database: Mutex<Connection>,
}

impl MonitorStore {
    pub fn start(self: &Arc<Self>) {
        for entry in &self.entries {
            let monitor = entry.monitor.clone();
            let id = entry.id;
            let name = entry.name.clone();
            let history_limit = entry.history_limit;
            let db_limit = entry.db_limit;
            let interval = entry.interval;
            let store = self.clone();

            tokio::spawn(async move {
                let mut ticker = time::interval(interval);

                loop {
                    ticker.tick().await;

                    match monitor.pull().await {
                        Ok(result) => {
                            store
                                .update(id, &name, history_limit, db_limit, result)
                                .await;
                        }

                        Err(error) => {
                            eprintln!("monitor '{name}' failed: {error}");

                            store
                                .update(
                                    id,
                                    &name,
                                    history_limit,
                                    db_limit,
                                    MonitorResult::Status(StatusKind::NotOperational),
                                )
                                .await;
                        }
                    }
                }
            });
        }
    }

    async fn update(
        &self,
        id: u32,
        name: &str,
        history_limit: usize,
        db_limit: usize,
        result: MonitorResult,
    ) {
        let now = Local::now();
        let timestamp = now.timestamp_millis();

        if let Err(error) = self.persist(id, timestamp, db_limit, &result) {
            eprintln!("failed to persist monitor '{name}': {error}");
        }

        let time = now.to_rfc3339();

        let mut states = self.states.write().await;

        match result {
            MonitorResult::Status(status) => {
                let state = states.entry(id).or_insert_with(|| MonitorState::Status {
                    status,
                    history: VecDeque::new(),
                });

                if let MonitorState::Status {
                    status: current_status,
                    history,
                } = state
                {
                    *current_status = status;

                    history.push_back(HistoryPoint {
                        time: time.clone(),
                        status,
                    });

                    if history.len() > history_limit {
                        history.remove(0);
                    }
                }
            }

            MonitorResult::Latency { status, value } => {
                let state = states.entry(id).or_insert_with(|| MonitorState::Latency {
                    status,
                    latency: VecDeque::new(),
                });

                if let MonitorState::Latency {
                    status: current_status,
                    latency,
                } = state
                {
                    *current_status = status;

                    latency.push_back(LatencyPoint {
                        time: time.clone(),
                        value,
                    });

                    if latency.len() > history_limit {
                        latency.remove(0);
                    }
                }
            }
        }

        let current = *self.updates.borrow();
        let _ = self.updates.send(current.wrapping_add(1));
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.updates.subscribe()
    }

    fn persist(
        &self,
        monitor_id: u32,
        time: i64,
        db_limit: usize,
        result: &MonitorResult,
    ) -> Result<()> {
        let database = self.database.lock().unwrap();

        match result {
            MonitorResult::Status(status) => {
                database.execute(
                    r#"
                    INSERT INTO monitor_results
                        (monitor_id, time, status, latency)
                    VALUES (?1, ?2, ?3, NULL)
                    "#,
                    rusqlite::params![monitor_id, time, *status as i64,],
                )?;
            }

            MonitorResult::Latency { status, value } => {
                database.execute(
                    r#"
                    INSERT INTO monitor_results
                        (monitor_id, time, status, latency)
                    VALUES (?1, ?2, ?3, ?4)
                    "#,
                    rusqlite::params![monitor_id, time, *status as i64, *value as i64,],
                )?;
            }
        }

        database.execute(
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

#[derive(Clone)]
pub struct MonitorEntry {
    pub id: u32,
    pub group: String,
    pub name: String,
    pub description: String,
    pub interval: Duration,
    pub history_limit: usize,
    pub db_limit: usize,
    pub monitor: Arc<dyn Monitor>,
}

#[derive(Debug, Clone)]
pub enum MonitorState {
    Status {
        status: StatusKind,
        history: VecDeque<HistoryPoint>,
    },

    Latency {
        status: StatusKind,
        latency: VecDeque<LatencyPoint>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSnapshot {
    title: String,
    message: String,
    status: Status,
    groups: Vec<StatusGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusGroup {
    name: String,
    components: Vec<Component>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
enum Component {
    #[serde(rename = "status")]
    Status {
        name: String,
        description: String,
        status: StatusKind,
    },

    #[serde(rename = "history")]
    History {
        name: String,
        description: String,
        status: StatusKind,
        history: VecDeque<HistoryPoint>,
    },

    #[serde(rename = "latency")]
    Latency {
        name: String,
        description: String,
        status: StatusKind,

        #[serde(rename = "latencyUnit")]
        latency_unit: String,

        latency: VecDeque<LatencyPoint>,
    },
}

fn load_state(
    database: &Connection,
    monitor_id: u32,
    name: &str,
    history_limit: usize,
) -> Result<Option<MonitorState>> {
    let mut statement = database.prepare(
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

        let status = StatusKind::from_i64(status_value)
            .ok_or_else(|| anyhow::anyhow!("invalid status {status_value} for monitor '{name}'"))?;

        if latest_status.is_none() {
            latest_status = Some(status);
        }

        let time = chrono::DateTime::from_timestamp_millis(timestamp)
            .ok_or_else(|| anyhow::anyhow!("invalid timestamp {timestamp} for monitor '{name}'"))?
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

pub fn build_store(config: &Config) -> Result<MonitorStore> {
    let (updates, _) = watch::channel(0u64);

    let database = Connection::open(&config.database)?;

    database.execute_batch(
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

    let mut entries = Vec::new();
    let mut states = HashMap::new();

    for group in &config.groups {
        for monitor_config in &group.monitors {
            let (id, name, description, interval, history_limit, db_limit) =
                monitor_info(monitor_config);

            entries.push(MonitorEntry {
                id,
                group: group.name.clone(),
                name,
                description,
                interval,
                history_limit,
                db_limit,
                monitor: Arc::from(build_monitor(monitor_config)?),
            });
        }
    }

    for entry in &entries {
        if let Some(state) = load_state(&database, entry.id, &entry.name, entry.history_limit)? {
            states.insert(entry.id, state);
        }
    }

    Ok(MonitorStore {
        entries,
        states: RwLock::new(states),
        updates,
        database: Mutex::new(database),
    })
}

pub async fn build_snapshot(
    store: &MonitorStore,
    title: String,
    message: String,
) -> StatusSnapshot {
    let states = store.states.read().await;

    let mut groups = Vec::new();

    let mut group_names = Vec::new();

    for entry in &store.entries {
        if !group_names.contains(&entry.group) {
            group_names.push(entry.group.clone());
        }
    }

    for group_name in group_names {
        let components = store
            .entries
            .iter()
            .filter(|entry| entry.group == group_name)
            .map(|entry| build_component(entry, states.get(&entry.id)))
            .collect();

        groups.push(StatusGroup {
            name: group_name,
            components,
        });
    }

    let overall_status = groups
        .iter()
        .flat_map(|group| &group.components)
        .map(component_status)
        .max_by_key(|status| status.severity())
        .unwrap_or(StatusKind::Operational);

    StatusSnapshot {
        title,
        message,
        status: Status {
            status: overall_status,
        },
        groups,
    }
}

fn build_component(entry: &MonitorEntry, state: Option<&MonitorState>) -> Component {
    let Some(state) = state else {
        /*
         * A monitor hasn't completed its first pull yet.
         */
        return Component::Status {
            name: entry.name.clone(),
            description: entry.description.clone(),
            status: StatusKind::Degraded,
        };
    };

    match state {
        MonitorState::Status { status, history } => Component::History {
            name: entry.name.clone(),
            description: entry.description.clone(),
            status: *status,
            history: history.clone(),
        },

        MonitorState::Latency { status, latency } => Component::Latency {
            name: entry.name.clone(),
            description: entry.description.clone(),
            status: *status,
            latency_unit: "ms".to_string(),
            latency: latency.clone(),
        },
    }
}

fn component_status(component: &Component) -> StatusKind {
    match component {
        Component::Status { status, .. }
        | Component::History { status, .. }
        | Component::Latency { status, .. } => *status,
    }
}
