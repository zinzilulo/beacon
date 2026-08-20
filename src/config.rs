use serde::Deserialize;
use std::collections::HashMap;
use toml::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub database: String,
    pub title: String,
    pub message: String,
    pub groups: Vec<GroupConfig>,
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
        headers: HashMap<String, String>,
    },
}
