use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashMap, time::Instant};
use tokio::time::{self, Duration};

use crate::{
    config::MonitorConfig,
    message::{MonitorResult, StatusKind},
    monitor::{Monitor, MonitorFuture},
};

fn expected_to_json(value: &toml::Value) -> Result<serde_json::Value> {
    Ok(serde_json::to_value(value)?)
}

macro_rules! monitor_info {
    ($($variant:ident),+ $(,)?) => {
        pub fn monitor_info(config: &MonitorConfig) -> (u32, String, String, Duration, usize, usize, Vec<u32>) {
            match config {
                $(
                    MonitorConfig::$variant {
                        id,
                        name,
                        description,
                        interval_seconds,
                        history_limit,
                        db_limit,
                        notify,
                        ..
                    }
                )|+ => (
                    *id,
                    name.clone(),
                    description.clone(),
                    Duration::from_secs(*interval_seconds),
                    *history_limit,
                    *db_limit,
                    notify.clone(),
                ),
            }
        }
    };
}

monitor_info!(Health, Latency, HttpJson, Docker);

pub fn build_monitor(config: &MonitorConfig) -> Result<Box<dyn Monitor>> {
    match config {
        MonitorConfig::Health { url, headers, .. } => {
            Ok(Box::new(HealthMonitor::new(url.clone(), headers.clone())))
        }

        MonitorConfig::Latency { url, headers, .. } => {
            Ok(Box::new(LatencyMonitor::new(url.clone(), headers.clone())))
        }

        MonitorConfig::HttpJson {
            url,
            headers,
            query,
            expected,
            ..
        } => Ok(Box::new(HttpJsonMonitor::new(
            url.clone(),
            headers.clone(),
            query.clone(),
            expected_to_json(expected)?,
        ))),

        MonitorConfig::Docker { container, .. } => {
            Ok(Box::new(DockerMonitor::new(container.clone())?))
        }
    }
}

struct HealthMonitor {
    url: String,
    client: reqwest::Client,
    headers: HashMap<String, String>,
}

impl HealthMonitor {
    fn new(url: String, headers: HashMap<String, String>) -> Self {
        Self {
            url,
            client: reqwest::Client::new(),
            headers,
        }
    }
}

impl Monitor for HealthMonitor {
    fn pull(&self) -> MonitorFuture {
        let client = self.client.clone();
        let url = self.url.clone();
        let headers = self.headers.clone();

        Box::pin(async move {
            let request = headers
                .iter()
                .fold(client.get(url), |request, (name, value)| {
                    request.header(name, value)
                });

            let result = time::timeout(Duration::from_secs(10), request.send()).await;

            let status = match result {
                Ok(Ok(response)) if response.status().is_success() => StatusKind::Operational,

                Ok(Ok(_)) => StatusKind::Degraded,

                _ => StatusKind::NotOperational,
            };

            Ok(MonitorResult::Status(status))
        })
    }
}

struct LatencyMonitor {
    url: String,
    client: reqwest::Client,
    headers: HashMap<String, String>,
}

impl LatencyMonitor {
    fn new(url: String, headers: HashMap<String, String>) -> Self {
        Self {
            url,
            client: reqwest::Client::new(),
            headers,
        }
    }
}

impl Monitor for LatencyMonitor {
    fn pull(&self) -> MonitorFuture {
        let client = self.client.clone();
        let url = self.url.clone();
        let headers = self.headers.clone();

        Box::pin(async move {
            let start = Instant::now();

            let request = headers
                .iter()
                .fold(client.get(url), |request, (name, value)| {
                    request.header(name, value)
                });

            let result = time::timeout(Duration::from_secs(10), request.send()).await;

            match result {
                Ok(Ok(response)) => {
                    let latency = start.elapsed().as_millis().min(u32::MAX as u128) as u32;

                    let status = if response.status().is_success() {
                        StatusKind::Operational
                    } else {
                        StatusKind::Degraded
                    };

                    Ok(MonitorResult::Latency {
                        status,
                        value: latency,
                    })
                }

                _ => Ok(MonitorResult::Latency {
                    status: StatusKind::NotOperational,
                    value: 0,
                }),
            }
        })
    }
}

struct HttpJsonMonitor {
    url: String,
    headers: HashMap<String, String>,
    query: String,
    expected: Value,
    client: reqwest::Client,
}

impl HttpJsonMonitor {
    fn new(url: String, headers: HashMap<String, String>, query: String, expected: Value) -> Self {
        Self {
            url,
            headers,
            query,
            expected,
            client: reqwest::Client::new(),
        }
    }
}

impl Monitor for HttpJsonMonitor {
    fn pull(&self) -> MonitorFuture {
        let client = self.client.clone();
        let url = self.url.clone();
        let headers = self.headers.clone();
        let query = self.query.clone();
        let expected = self.expected.clone();

        Box::pin(async move {
            let request = headers
                .iter()
                .fold(client.get(url), |request, (name, value)| {
                    request.header(name, value)
                });

            let result = time::timeout(Duration::from_secs(10), request.send()).await;

            let status = match result {
                Ok(Ok(response)) if response.status().is_success() => {
                    match response.json::<Value>().await {
                        Ok(json) => match json.pointer(&query) {
                            Some(actual) if actual == &expected => StatusKind::Operational,

                            Some(_) => StatusKind::Degraded,

                            None => StatusKind::NotOperational,
                        },

                        Err(_) => StatusKind::NotOperational,
                    }
                }

                Ok(Ok(_)) => StatusKind::Degraded,

                _ => StatusKind::NotOperational,
            };

            Ok(MonitorResult::Status(status))
        })
    }
}

struct DockerMonitor {
    container: String,
    client: reqwest::Client,
}

impl DockerMonitor {
    fn new(container: String) -> Result<Self> {
        let client = reqwest::Client::builder()
            .unix_socket("/var/run/docker.sock")
            .build()?;

        Ok(Self { container, client })
    }
}

impl Monitor for DockerMonitor {
    fn pull(&self) -> MonitorFuture {
        let client = self.client.clone();
        let container = self.container.clone();

        Box::pin(async move {
            let url = format!("http://localhost/containers/{container}/json");

            let result = time::timeout(Duration::from_secs(10), client.get(url).send()).await;

            let status = match result {
                Ok(Ok(response)) if response.status().is_success() => {
                    match response.json::<DockerInspect>().await {
                        Ok(info) => match info.state.and_then(|state| state.status).as_deref() {
                            Some("running") => StatusKind::Operational,

                            Some("restarting" | "paused") => StatusKind::Degraded,

                            Some("created" | "exited" | "dead") => StatusKind::NotOperational,

                            _ => StatusKind::Degraded,
                        },

                        Err(_) => StatusKind::Degraded,
                    }
                }

                _ => StatusKind::NotOperational,
            };

            Ok(MonitorResult::Status(status))
        })
    }
}

#[derive(Debug, Deserialize)]
struct DockerInspect {
    #[serde(rename = "State")]
    state: Option<DockerState>,
}

#[derive(Debug, Deserialize)]
struct DockerState {
    #[serde(rename = "Status")]
    status: Option<String>,
}
