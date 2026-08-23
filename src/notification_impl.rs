use anyhow::{Result, anyhow};
use reqwest::Client;
use serde::Deserialize;
use std::sync::Arc;

use crate::{
    config::{MonitorEntry, NotificationConfig},
    message::{MonitorResult, StatusKind},
    notify::{NotificationFuture, NotificationProvider},
};

macro_rules! notification_info {
    ($($variant:ident),+ $(,)?) => {
        pub fn notification_info(config: &NotificationConfig) -> u32 {
            match config {
                $(
                    NotificationConfig::$variant {
                        id,
                        ..
                    }
                )|+ => *id,
            }
        }
    };
}

notification_info!(Telegram);

pub fn build_notification_provider(
    config: &NotificationConfig,
) -> Result<Arc<dyn NotificationProvider>> {
    match config {
        NotificationConfig::Telegram { token, chat_id, .. } => Ok(Arc::new(
            TelegramNotificationProvider::new(token.clone(), chat_id.clone()),
        )),
    }
}

struct TelegramNotificationProvider {
    client: Client,
    token: String,
    chat_id: String,
}

impl TelegramNotificationProvider {
    fn new(token: String, chat_id: String) -> Self {
        Self {
            client: Client::new(),
            token,
            chat_id,
        }
    }
}

#[derive(Debug, Deserialize)]
struct TelegramResponse {
    ok: bool,
    description: Option<String>,
}

impl NotificationProvider for TelegramNotificationProvider {
    fn notify(
        &self,
        monitor: &MonitorEntry,
        previous: Option<MonitorResult>,
        current: MonitorResult,
    ) -> NotificationFuture {
        let client = self.client.clone();
        let token = self.token.clone();
        let chat_id = self.chat_id.clone();
        let name = monitor.name.clone();

        Box::pin(async move {
            let text = format_notification(&name, previous.as_ref(), &current);

            let response = client
                .post(format!("https://api.telegram.org/bot{token}/sendMessage"))
                .form(&[("chat_id", chat_id.as_str()), ("text", text.as_str())])
                .send()
                .await?;

            let result: TelegramResponse = response.json().await?;

            if !result.ok {
                return Err(anyhow!(
                    "Telegram API error: {}",
                    result
                        .description
                        .unwrap_or_else(|| "unknown error".to_string())
                ));
            }

            Ok(())
        })
    }
}

fn format_notification(
    name: &str,
    previous: Option<&MonitorResult>,
    current: &MonitorResult,
) -> String {
    let previous_status = previous
        .map(monitor_result_status)
        .map(status_name)
        .unwrap_or("Unknown");

    let current_status = status_name(monitor_result_status(current));

    match current {
        MonitorResult::Status(_) => {
            format!(
                "Monitor status changed\n\n\
                 {name}\n\
                 {previous_status} → {current_status}"
            )
        }

        MonitorResult::Latency { value, .. } => {
            format!(
                "Monitor status changed\n\n\
                 {name}\n\
                 {previous_status} → {current_status}\n\
                 Latency: {value} ms"
            )
        }
    }
}

fn monitor_result_status(result: &MonitorResult) -> StatusKind {
    match result {
        MonitorResult::Status(status) => *status,

        MonitorResult::Latency { status, .. } => *status,
    }
}

fn status_name(status: StatusKind) -> &'static str {
    match status {
        StatusKind::Operational => "Operational",
        StatusKind::Maintaining => "Maintaining",
        StatusKind::Degraded => "Degraded",
        StatusKind::NotOperational => "Not operational",
    }
}
