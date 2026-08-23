use anyhow::Result;
use std::{collections::HashMap, pin::Pin, sync::Arc};

use crate::{
    config::Config,
    message::MonitorResult,
    monitor_impl::{build_monitor, monitor_info},
};

pub type MonitorFuture = Pin<Box<dyn Future<Output = Result<MonitorResult>> + Send>>;

pub trait Monitor: Send + Sync {
    fn pull(&self) -> MonitorFuture;
}

pub struct MonitorRegistry {
    pub monitors: HashMap<u32, Arc<dyn Monitor>>,
}

impl MonitorRegistry {
    pub fn get(&self, id: u32) -> Option<&Arc<dyn Monitor>> {
        self.monitors.get(&id)
    }
}

pub fn build_monitor_registry(config: &Config) -> Result<MonitorRegistry> {
    let mut monitors = HashMap::new();
    for group in &config.groups {
        for monitor_config in &group.monitors {
            let (id, ..) = monitor_info(monitor_config);
            monitors.insert(id, Arc::from(build_monitor(monitor_config)?));
        }
    }
    Ok(MonitorRegistry { monitors })
}
