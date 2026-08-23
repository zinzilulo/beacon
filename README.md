# Beacon

Beacon is a delightfully simple status page and service monitor.

![Beacon status page](./assets/screenshot.png)

## Configure

Beacon is configured with a TOML file.

```toml
database = "monitor.db"
title = "Status"
message = "Check back here for updates about incidents, maintenance, or degraded performance."

[[notifications]]
type = "telegram"
id = 1
token = "BOT_TOKEN"
chat_id = "CHAT_ID"

[[groups]]
name = "Web"

[[groups.monitors]]
type = "health"
id = 1
name = "Website"
description = "Website health"
url = "https://example.com"
interval_seconds = 30
history_limit = 100
db_limit = 1000
notify = [1]

[[groups.monitors]]
type = "latency"
id = 2
name = "example.com"
description = "Server latency."
url = "https://example.com"
interval_seconds = 30
history_limit = 100
db_limit = 1000
notify = [1]

[[groups.monitors]]
type = "http_json"
id = 3
name = "HTTP JSON Query"
description = "Container health"
url = "https://example.com/api"
interval_seconds = 30
history_limit = 100
db_limit = 1000
query = "/state/status/running"
expected = true
notify = [1]
headers = { Authorization = "Bearer Token" }

[[groups]]
name = "Docker"

[[groups.monitors]]
type = "docker"
id = 4
name = "Web Container"
description = "Web application container"
container = "my-web-container"
interval_seconds = 30
history_limit = 100
db_limit = 1000
notify = [1]
```

### Groups

Monitors are organized into groups:

```toml
[[groups]]
name = "Web"
```

Each group can contain any number of monitors:

```toml
[[groups.monitors]]
type = "health"
id = 1
name = "Website"
description = "Website health"
url = "https://example.com"
interval_seconds = 30
history_limit = 100
db_limit = 1000
```

### History

`history_limit` controls the number of results kept in memory and displayed on the status page.

`db_limit` controls the number of results retained in the SQLite database.

Both limits are applied independently:

```toml
history_limit = 100
db_limit = 1000
```

### Notifications

Beacon can send notifications when a monitor's status changes.

Notification providers are configured separately and referenced by ID from individual monitors:

```toml
[[notifications]]
type = "telegram"
id = 1
token = "BOT_TOKEN"
chat_id = "CHAT_ID"
```

A monitor can reference one or more notification providers:

```toml
[[groups.monitors]]
type = "health"
id = 1
name = "Website"
description = "Website health"
url = "https://example.com"
interval_seconds = 30
history_limit = 100
db_limit = 1000
notify = [1]
```

Notifications are sent when the monitor's status changes. For latency monitors, the notification also includes the measured latency.

## WebSocket

The status page receives monitor updates through a WebSocket connection at `/ws`.

Update the WebSocket path in the static page according to your deployment.

The server sends a JSON snapshot when a client connects and whenever a monitor updates.

## Extend

Beacon monitors are implemented through the `Monitor` trait. Notification providers are implemented through the `NotificationProvider` trait.

### Add a monitor

To add a new monitor type, add a corresponding configuration variant and implementation.

#### Configuration

Add a variant to `MonitorConfig`:

```rust
// config.rs

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum MonitorConfig {
    // ...
    #[serde(rename = "custom")]
    Custom {
        id: u32,
        name: String,
        description: String,
        url: String,
        interval_seconds: u64,
        history_limit: usize,
        db_limit: usize,

        #[serde(default)]
        notify: Vec<u32>,
    },
}
```

#### Monitor metadata

Add the new variant to `monitor_info`:

```rust
// monitor_impl.rs

monitor_info!(..., Custom);
```

#### Build the monitor

Add the new monitor to `build_monitor`:

```rust
pub fn build_monitor(config: &MonitorConfig) -> Result<Box<dyn Monitor>> {
    match config {
        // ...
        MonitorConfig::Custom { url, .. } => {
            Ok(Box::new(CustomMonitor::new(url.clone())))
        }
    }
}
```

#### Implement the monitor

Create the monitor implementation:

```rust
struct CustomMonitor {
    url: String,
}

impl CustomMonitor {
    fn new(url: String) -> Self {
        Self { url }
    }
}

impl Monitor for CustomMonitor {
    fn pull(&self) -> MonitorFuture {
        // Perform the check and return the monitor result.
    }
}
```

The implementation should perform one check when `pull` is called and return the result using the same `MonitorFuture` type as the other monitors.

### Add a notification provider

Notification providers are implemented through the `NotificationProvider` trait. To add a new provider, add a corresponding configuration variant, metadata, and provider implementation.

#### Configuration

Add a variant to `NotificationConfig`:

```rust
// config.rs

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum NotificationConfig {
    // ...
    #[serde(rename = "custom")]
    Custom {
        id: u32,
        // Provider-specific configuration.
    },
}
```

Providers are referenced by ID from monitors:

```toml
[[notifications]]
type = "custom"
id = 2
```

```toml
[[groups.monitors]]
type = "health"
id = 1
name = "Website"
description = "Website health"
url = "https://example.com"
interval_seconds = 30
history_limit = 100
db_limit = 1000
notify = [2]
```

#### Provider metadata

Add the new variant to `notification_info`:

```rust
// notification_impl.rs

notification_info!(Telegram, Custom);
```

#### Build the provider

Add the provider to `build_notification_provider`:

```rust
pub fn build_notification_provider(
    config: &NotificationConfig,
) -> Result<Arc<dyn NotificationProvider>> {
    match config {
        // ...
        NotificationConfig::Custom { .. } => {
            Ok(Arc::new(CustomNotificationProvider::new(/* ... */)))
        }
    }
}
```

#### Implement the provider

Create the provider implementation:

```rust
struct CustomNotificationProvider {
    // Provider-specific state.
}

impl CustomNotificationProvider {
    fn new(/* ... */) -> Self {
        Self {
            // ...
        }
    }
}

impl NotificationProvider for CustomNotificationProvider {
    fn notify(
        &self,
        monitor: &MonitorEntry,
        previous: Option<MonitorResult>,
        current: MonitorResult,
    ) -> NotificationFuture {
        // Send the notification.
    }
}
```

The implementation should send one notification when `notify` is called and return the result using the same `NotificationFuture` type as the other providers.

## License

MIT.
