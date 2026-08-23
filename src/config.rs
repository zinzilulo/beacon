use serde::Deserialize;
use std::collections::HashMap;
use tokio::time::Duration;
use toml::Value;

#[derive(Clone)]
pub struct MonitorEntry {
    pub id: u32,
    pub group: String,
    pub name: String,
    pub description: String,
    pub interval: Duration,
    pub history_limit: usize,
    pub db_limit: usize,
    pub notify: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub database: String,
    pub title: String,
    pub message: String,
    pub groups: Vec<GroupConfig>,

    #[serde(default)]
    pub notifications: Vec<NotificationConfig>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupConfig {
    pub name: String,
    pub monitors: Vec<MonitorConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum MonitorConfig {
    #[serde(rename = "health")]
    Health {
        id: u32,
        name: String,
        description: String,
        url: String,
        interval_seconds: u64,
        history_limit: usize,
        db_limit: usize,

        #[serde(default)]
        notify: Vec<u32>,

        #[serde(default)]
        headers: HashMap<String, String>,
    },

    #[serde(rename = "latency")]
    Latency {
        id: u32,
        name: String,
        description: String,
        url: String,
        interval_seconds: u64,
        history_limit: usize,
        db_limit: usize,

        #[serde(default)]
        notify: Vec<u32>,

        #[serde(default)]
        headers: HashMap<String, String>,
    },

    #[serde(rename = "docker")]
    Docker {
        id: u32,
        name: String,
        description: String,
        container: String,
        interval_seconds: u64,
        history_limit: usize,
        db_limit: usize,

        #[serde(default)]
        notify: Vec<u32>,
    },

    #[serde(rename = "http_json")]
    HttpJson {
        id: u32,
        name: String,
        description: String,
        url: String,
        interval_seconds: u64,
        history_limit: usize,
        db_limit: usize,
        query: String,
        expected: Value,

        #[serde(default)]
        notify: Vec<u32>,

        #[serde(default)]
        headers: HashMap<String, String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum NotificationConfig {
    #[serde(rename = "telegram")]
    Telegram {
        id: u32,
        token: String,
        chat_id: String,
    },
}
