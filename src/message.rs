use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StatusKind {
    Operational = 0,
    Maintaining = 1,
    Degraded = 2,
    NotOperational = 3,
}

impl StatusKind {
    pub fn severity(self) -> u8 {
        match self {
            StatusKind::Operational => 0,
            StatusKind::Maintaining => 1,
            StatusKind::Degraded => 2,
            StatusKind::NotOperational => 3,
        }
    }

    pub fn from_i64(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::Operational),
            1 => Some(Self::Maintaining),
            2 => Some(Self::Degraded),
            3 => Some(Self::NotOperational),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub time: String,
    pub status: StatusKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatencyPoint {
    pub time: String,
    pub value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub status: StatusKind,
}

#[derive(Debug, Clone, Copy)]
pub enum MonitorResult {
    Status(StatusKind),

    Latency { status: StatusKind, value: u32 },
}

impl MonitorResult {
    pub fn status(&self) -> StatusKind {
        match self {
            MonitorResult::Status(status) => *status,
            MonitorResult::Latency { status, .. } => *status,
        }
    }
}
