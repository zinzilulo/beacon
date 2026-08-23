mod config;
mod database;
mod message;
mod monitor;
mod monitor_impl;
mod notification_impl;
mod notify;
mod snapshot;

use anyhow::Result;
use axum::{
    Router,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::Response,
    routing::get,
};
use chrono::Local;
use std::{
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    sync::Arc,
};
use tokio::{
    sync::{RwLock, watch},
    time,
};

use crate::{
    config::{Config, MonitorEntry},
    database::{Database, Persistence},
    message::{HistoryPoint, LatencyPoint, MonitorResult, StatusKind},
    monitor::{MonitorRegistry, build_monitor_registry},
    monitor_impl::monitor_info,
    notify::{NotificationRegistry, build_notification_registry},
    snapshot::{MonitorState, build_snapshot},
};

pub struct AppState {
    title: String,
    message: String,
    entries: Vec<MonitorEntry>,
    states: RwLock<HashMap<u32, MonitorState>>,
    updates: watch::Sender<u64>,
    database: Database,
    monitor_registry: MonitorRegistry,
    notification_providers_registry: NotificationRegistry,
}

pub fn build_state(config: &Config) -> Result<AppState> {
    let (updates, _) = watch::channel(0u64);

    let database = database::open(config.database.clone())?;

    let mut entries = Vec::new();
    let mut states = HashMap::new();

    for group in &config.groups {
        for monitor_config in &group.monitors {
            let (id, name, description, interval, history_limit, db_limit, notify) =
                monitor_info(monitor_config);

            entries.push(MonitorEntry {
                id,
                group: group.name.clone(),
                name,
                description,
                interval,
                history_limit,
                db_limit,
                notify,
            });
        }
    }

    for entry in &entries {
        if let Some(state) = database.load_state(entry.id, &entry.name, entry.history_limit)? {
            states.insert(entry.id, state);
        }
    }

    Ok(AppState {
        title: config.title.clone(),
        message: config.message.clone(),
        entries,
        states: RwLock::new(states),
        updates,
        database,
        monitor_registry: build_monitor_registry(config)?,
        notification_providers_registry: build_notification_registry(config.notifications.clone())?,
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let config_text = tokio::fs::read_to_string("config.toml").await?;
    let config: Config = toml::from_str(&config_text)?;

    let state = Arc::new(build_state(&config)?);
    state.spawn_monitors();

    let app = Router::new().route("/ws", get(websocket)).with_state(state);

    let address = SocketAddr::from(([0, 0, 0, 0], 3000));
    println!("status page listening on http://{address}");
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn websocket(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: Arc<AppState>) {
    if send_snapshot(&mut socket, &state).await.is_err() {
        return;
    }

    let mut updates = state.updates.subscribe();

    loop {
        if updates.changed().await.is_err() {
            break;
        }

        if send_snapshot(&mut socket, &state).await.is_err() {
            break;
        }
    }
}

async fn send_snapshot(socket: &mut WebSocket, state: &AppState) -> Result<(), ()> {
    let states = state.states.read().await;
    let snapshot = build_snapshot(
        &states,
        &state.entries,
        state.title.clone(),
        state.message.clone(),
    );

    let json = match serde_json::to_string(&snapshot) {
        Ok(json) => json,

        Err(error) => {
            eprintln!("failed to serialize status: {error}");
            return Err(());
        }
    };

    socket
        .send(Message::Text(json.into()))
        .await
        .map_err(|_| ())
}

impl AppState {
    pub fn spawn_monitors(self: &Arc<Self>) {
        for entry in &self.entries {
            let entry = entry.clone();
            let store = self.clone();

            tokio::spawn(async move {
                store.run_monitor(entry).await;
            });
        }
    }

    async fn run_monitor(self: Arc<Self>, entry: MonitorEntry) {
        let mut ticker = time::interval(entry.interval);

        loop {
            ticker.tick().await;

            let result = match self.monitor_registry.get(entry.id).unwrap().pull().await {
                Ok(result) => result,

                Err(error) => {
                    eprintln!("monitor '{}' failed: {error}", entry.name);

                    MonitorResult::Status(StatusKind::NotOperational)
                }
            };

            if let Err(error) = self.update(&entry, result).await {
                eprintln!("failed to update monitor '{}': {error}", entry.name);
            }
        }
    }

    async fn update(&self, entry: &MonitorEntry, result: MonitorResult) -> Result<()> {
        let now = Local::now();

        if let Err(error) =
            self.database
                .persist(entry.id, now.timestamp_millis(), entry.db_limit, &result)
        {
            eprintln!("failed to persist monitor '{}': {error}", entry.name);
        }

        let time = now.to_rfc3339();

        let previous = {
            let mut states = self.states.write().await;

            let state = states.get_mut(&entry.id);

            match (state, result) {
                (
                    Some(MonitorState::Status {
                        status: current_status,
                        history,
                    }),
                    MonitorResult::Status(status),
                ) => {
                    let previous = MonitorResult::Status(*current_status);

                    *current_status = status;

                    history.push_back(HistoryPoint { time, status });

                    if history.len() > entry.history_limit {
                        history.pop_front();
                    }

                    Some(previous)
                }

                (
                    Some(MonitorState::Latency {
                        status: current_status,
                        latency,
                    }),
                    MonitorResult::Latency { status, value },
                ) => {
                    let previous = MonitorResult::Latency {
                        status: *current_status,
                        value: latency.back().map(|point| point.value).unwrap_or(0),
                    };

                    *current_status = status;

                    latency.push_back(LatencyPoint { time, value });

                    if latency.len() > entry.history_limit {
                        latency.pop_front();
                    }

                    Some(previous)
                }

                (Some(MonitorState::Status { .. }), MonitorResult::Latency { .. }) => {
                    anyhow::bail!("monitor '{}' changed from status to latency", entry.name);
                }

                (Some(MonitorState::Latency { .. }), MonitorResult::Status { .. }) => {
                    anyhow::bail!("monitor '{}' changed from latency to status", entry.name);
                }

                (None, MonitorResult::Status(status)) => {
                    states.insert(
                        entry.id,
                        MonitorState::Status {
                            status,
                            history: VecDeque::from([HistoryPoint { time, status }]),
                        },
                    );

                    None
                }

                (None, MonitorResult::Latency { status, value }) => {
                    states.insert(
                        entry.id,
                        MonitorState::Latency {
                            status,
                            latency: VecDeque::from([LatencyPoint { time, value }]),
                        },
                    );

                    None
                }
            }
        };

        self.notify(entry, previous, result).await;

        let current = *self.updates.borrow();
        let _ = self.updates.send(current.wrapping_add(1));

        Ok(())
    }

    async fn notify(
        &self,
        entry: &MonitorEntry,
        previous: Option<MonitorResult>,
        current: MonitorResult,
    ) {
        if previous.as_ref().map(MonitorResult::status) == Some(current.status()) {
            return;
        }

        for provider_id in &entry.notify {
            let Some(provider) = self.notification_providers_registry.get(*provider_id) else {
                eprintln!(
                    "monitor '{}' references unknown notification provider {}",
                    entry.name, provider_id
                );
                continue;
            };

            if let Err(error) = provider.notify(entry, previous, current).await {
                eprintln!(
                    "notification provider {} failed for monitor '{}': {error}",
                    provider_id, entry.name
                );
            }
        }
    }
}
