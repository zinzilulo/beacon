# Beacon

Beacon is a delightfully simple status page and service monitor.

## Configure

Beacon is configured with a TOML file.

```toml
database = "monitor.db"
title = "Status"
message = "Check back here for updates about incidents, maintenance, or degraded performance."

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

[[groups.monitors]]
type = "latency"
id = 2
name = "example.com"
description = "Server latency."
url = "https://example.com"
interval_seconds = 30
history_limit = 100
db_limit = 1000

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

[groups.monitors.headers]
Authorization = "Bearer Token"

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

## WebSocket

The status page receives monitor updates through a WebSocket connection at `/ws`.

Update the WebSocket path in the static page according to your deployment.

The server sends a JSON snapshot when a client connects and whenever a monitor updates.

## Extend

Beacon monitors are implemented through the `Monitor` trait. To add a new monitor type, add a corresponding configuration variant and implementation.

### Configuration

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
    },
}
```

### Monitor metadata

Add the new variant to `monitor_info`:

```rust
// monitor_impl.rs

monitor_info!(..., Custom);
```

### Build the monitor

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

### Implement the monitor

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

The implementation should perform one check when `pull` is called and return the result using the same `MonitorFuture` type as the other monitor implementations.

## License

MIT.
