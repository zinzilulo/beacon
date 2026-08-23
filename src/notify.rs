use anyhow::Result;
use std::{collections::HashMap, pin::Pin, sync::Arc};

use crate::{
    config::{MonitorEntry, NotificationConfig},
    message::MonitorResult,
    notification_impl::{build_notification_provider, notification_info},
};

pub fn build_notification_registry(
    config: Vec<NotificationConfig>,
) -> Result<NotificationRegistry> {
    let providers = config
        .iter()
        .map(|config| {
            Ok((
                notification_info(config),
                build_notification_provider(config)?,
            ))
        })
        .collect::<Result<HashMap<_, _>>>()?;

    Ok(NotificationRegistry { providers })
}

pub type NotificationFuture = Pin<Box<dyn Future<Output = Result<()>> + Send>>;

pub trait NotificationProvider: Send + Sync {
    fn notify(
        &self,
        monitor: &MonitorEntry,
        previous: Option<MonitorResult>,
        current: MonitorResult,
    ) -> NotificationFuture;
}

pub struct NotificationRegistry {
    pub providers: HashMap<u32, Arc<dyn NotificationProvider>>,
}

impl NotificationRegistry {
    pub fn get(&self, id: u32) -> Option<&Arc<dyn NotificationProvider>> {
        self.providers.get(&id)
    }
}
