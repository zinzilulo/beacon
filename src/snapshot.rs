use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

use crate::{
    config::MonitorEntry,
    message::{HistoryPoint, LatencyPoint, Status, StatusKind},
};

#[derive(Debug, Clone)]
pub enum MonitorState {
    Status {
        status: StatusKind,
        history: VecDeque<HistoryPoint>,
    },

    Latency {
        status: StatusKind,
        latency: VecDeque<LatencyPoint>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSnapshot {
    title: String,
    message: String,
    status: Status,
    groups: Vec<StatusGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusGroup {
    name: String,
    components: Vec<Component>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
enum Component {
    #[serde(rename = "status")]
    Status {
        name: String,
        description: String,
        status: StatusKind,
    },

    #[serde(rename = "history")]
    History {
        name: String,
        description: String,
        status: StatusKind,
        history: VecDeque<HistoryPoint>,
    },

    #[serde(rename = "latency")]
    Latency {
        name: String,
        description: String,
        status: StatusKind,

        #[serde(rename = "latencyUnit")]
        latency_unit: String,

        latency: VecDeque<LatencyPoint>,
    },
}

pub fn build_snapshot(
    states: &HashMap<u32, MonitorState>,
    entries: &[MonitorEntry],
    title: String,
    message: String,
) -> StatusSnapshot {
    let mut groups = Vec::new();

    let mut group_names = Vec::new();

    for entry in entries {
        if !group_names.contains(&entry.group) {
            group_names.push(entry.group.clone());
        }
    }

    for group_name in group_names {
        let components = entries
            .iter()
            .filter(|entry| entry.group == group_name)
            .map(|entry| {
                build_component(
                    entry.name.clone(),
                    entry.description.clone(),
                    states.get(&entry.id).cloned(),
                )
            })
            .collect();

        groups.push(StatusGroup {
            name: group_name,
            components,
        });
    }

    let overall_status = groups
        .iter()
        .flat_map(|group| &group.components)
        .map(component_status)
        .max_by_key(|status| status.severity())
        .unwrap_or(StatusKind::Operational);

    StatusSnapshot {
        title,
        message,
        status: Status {
            status: overall_status,
        },
        groups,
    }
}

fn build_component(name: String, description: String, state: Option<MonitorState>) -> Component {
    let Some(state) = state else {
        /*
         * A monitor hasn't completed its first pull yet.
         */
        return Component::Status {
            name,
            description,
            status: StatusKind::Degraded,
        };
    };

    match state {
        MonitorState::Status { status, history } => Component::History {
            name,
            description,
            status,
            history: history.clone(),
        },

        MonitorState::Latency { status, latency } => Component::Latency {
            name,
            description,
            status,
            latency_unit: "ms".to_string(),
            latency: latency.clone(),
        },
    }
}

fn component_status(component: &Component) -> StatusKind {
    match component {
        Component::Status { status, .. }
        | Component::History { status, .. }
        | Component::Latency { status, .. } => *status,
    }
}
