//! Semantic Agent Bridge protocol: exposes component refs, current values, closed item sets,
//! and typed actions so AI agents can operate the UI directly without scraping raw trees.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Description of one argument accepted by an [`AgentAction`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentArg {
    pub name: String,
    pub kind: String,
}

/// One typed action a primitive exposes to the Agent Bridge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAction {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<AgentArg>,
}

impl AgentAction {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            args: Vec::new(),
        }
    }

    pub fn arg(mut self, name: impl Into<String>, kind: impl Into<String>) -> Self {
        self.args.push(AgentArg {
            name: name.into(),
            kind: kind.into(),
        });
        self
    }
}

/// Closed choice item exposed in an [`AgentSchema`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentItem {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Compact semantic snapshot of a single primitive instance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSchema {
    #[serde(rename = "ref")]
    pub id: String,
    pub component: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub open: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<AgentItem>,
    pub actions: Vec<AgentAction>,
}

impl AgentSchema {
    pub fn new(id: impl Into<String>, component: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            component: component.into(),
            label: label.into(),
            value: None,
            open: false,
            closed: false,
            items: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub fn value(mut self, value: impl Into<Value>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn maybe_value(mut self, value: Option<Value>) -> Self {
        self.value = value;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn closed_items(mut self, items: impl IntoIterator<Item = AgentItem>) -> Self {
        self.closed = true;
        self.items = items.into_iter().collect();
        self
    }

    pub fn action(mut self, action: AgentAction) -> Self {
        self.actions.push(action);
        self
    }
}

/// Snapshot of every registered primitive on screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentSnapshot {
    pub components: Vec<AgentSchema>,
}

impl AgentSnapshot {
    /// Look up by exact ref id OR by accessible label (case-insensitive), matching `@ui-sdk/core/agent`.
    pub fn find(&self, ref_or_label: &str) -> Option<&AgentSchema> {
        self.components.iter().find(|c| c.id == ref_or_label).or_else(|| {
            let needle = ref_or_label.to_ascii_lowercase();
            self.components
                .iter()
                .find(|c| c.label.to_ascii_lowercase() == needle)
        })
    }

    pub fn to_pretty_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentError {
    ComponentNotFound(String),
    UnknownAction { component: String, action: String },
    InvalidArgs { component: String, action: String, message: String },
    Blocked { component: String, reason: String },
}

impl std::fmt::Display for AgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ComponentNotFound(r) => write!(f, "component not found: {r}"),
            Self::UnknownAction { component, action } => {
                write!(f, "unknown action `{action}` on `{component}`")
            }
            Self::InvalidArgs {
                component,
                action,
                message,
            } => write!(f, "invalid args for `{component}.{action}`: {message}"),
            Self::Blocked { component, reason } => {
                write!(f, "action blocked on `{component}`: {reason}")
            }
        }
    }
}

impl std::error::Error for AgentError {}
