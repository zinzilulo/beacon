mod monitor_impl;

mod message;

mod config;
use config::Config;

mod monitor;
use monitor::{MonitorStore, build_snapshot, build_store};

use std::{net::SocketAddr, sync::Arc};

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

#[derive(Clone)]
pub struct AppState {
    title: String,
    message: String,
    store: Arc<MonitorStore>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let config_text = tokio::fs::read_to_string("config.toml").await?;
    let config: Config = toml::from_str(&config_text)?;

    let store = Arc::new(build_store(&config)?);

    store.start();

    let state = AppState {
        title: config.title,
        message: config.message,
        store,
    };

    let app = Router::new().route("/ws", get(websocket)).with_state(state);

    let address = SocketAddr::from(([0, 0, 0, 0], 3000));

    println!("status page listening on http://{address}");

    let listener = tokio::net::TcpListener::bind(address).await?;

    axum::serve(listener, app).await?;

    Ok(())
}

async fn websocket(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: AppState) {
    if send_snapshot(&mut socket, &state).await.is_err() {
        return;
    }

    let mut updates = state.store.subscribe();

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
    let snapshot = build_snapshot(&state.store, state.title.clone(), state.message.clone()).await;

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
