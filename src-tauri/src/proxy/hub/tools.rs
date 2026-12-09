//! The client's tool declarations, kept for the length of one exchange so a
//! reply can name tools the way the client declared them.
//!
//! Formats other than Responses have no namespaces, freeform tools or
//! `tool_search`, so encoders flatten them into plain functions and decoders
//! look the flat name up here to restore the client's shape (T5–T7).

use std::collections::HashMap;

use serde_json::{json, Value};

use super::ir::{CallKind, Tool, ToolKind};
use crate::proxy::error::ProxyError;
use crate::proxy::json_canonical::{canonical_json_string, short_sha256_hex};

pub const TOOL_SEARCH_NAME: &str = "tool_search";
pub const CUSTOM_INPUT_FIELD: &str = "input";
const MAX_NAME_LEN: usize = 64;
const CUSTOM_INPUT_DESCRIPTION: &str = "Raw string input for the original custom tool. Preserve formatting exactly and follow the original tool definition embedded in the description.";
const CUSTOM_METADATA_HEADING: &str = "Original tool definition:";

/// `<namespace>__<name>`, shortened with a hash suffix past 64 characters.
pub fn flat_name(namespace: &str, name: &str) -> String {
    let full = format!("{namespace}__{name}");
    if full.len() <= MAX_NAME_LEN {
        return full;
    }
    let suffix = format!("__{}", short_sha256_hex(full.as_bytes()));
    let limit = MAX_NAME_LEN.saturating_sub(suffix.len());
    let mut prefix = String::new();
    for ch in full.chars() {
        if prefix.len() + ch.len_utf8() > limit {
            break;
        }
        prefix.push(ch);
    }
    format!("{prefix}{suffix}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolIdentity {
    pub name: String,
    pub namespace: Option<String>,
    pub kind: CallKind,
}

/// A flat function as formats without namespaces see it.
#[derive(Clone, Debug)]
pub struct FlatTool {
    pub name: String,
    pub description: Option<String>,
    pub parameters: Value,
    pub strict: Option<bool>,
    pub cache: Option<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct ToolRegistry {
    by_flat: HashMap<String, ToolIdentity>,
    flat_by_identity: HashMap<(Option<String>, String), String>,
    /// Tools in declaration order, flattened.
    pub flat: Vec<FlatTool>,
    /// Input schemas by flat name (Gemini argument rectification).
    pub schemas: HashMap<String, Value>,
}

/// Normalizes a function schema to an object schema (T1).
pub fn object_schema(schema: Option<&Value>) -> Value {
    let mut schema = match schema {
        Some(Value::Object(map)) if !map.is_empty() => Value::Object(map.clone()),
        _ => return json!({"type": "object", "properties": {}}),
    };
    let object = schema.as_object_mut().expect("object");
    match object.get("type") {
        Some(Value::String(kind)) if kind == "object" => {}
        Some(Value::String(_))
            if !object.contains_key("properties")
                && !object.contains_key("oneOf")
                && !object.contains_key("anyOf") =>
        {
            // A non-object schema is left alone.
            return schema;
        }
        _ => {
            object.insert("type".into(), json!("object"));
        }
    }
    if object.contains_key("oneOf") && !object.contains_key("properties") {
        object.entry("properties").or_insert_with(|| json!({}));
    }
    schema
}

impl ToolRegistry {
    pub fn from_tools(tools: &[Tool]) -> Result<Self, ProxyError> {
        let mut registry = ToolRegistry::default();
        for tool in tools {
            registry.add(tool, None)?;
        }
        Ok(registry)
    }

    fn insert(&mut self, flat: FlatTool, identity: ToolIdentity) -> Result<(), ProxyError> {
        if let Some(existing) = self.by_flat.get(&flat.name) {
            if *existing == identity {
                return Ok(());
            }
            if identity.namespace.is_some() || existing.namespace.is_some() {
                return Err(ProxyError::InvalidRequest(crate::t!(
                    format!(
                        "tool {:?} collides with another tool after namespace flattening; rename one of them",
                        flat.name
                    ),
                    format!("工具 {:?} 在展开命名空间后与另一个工具同名；请重命名其中一个", flat.name)
                )));
            }
            return Ok(());
        }
        self.flat_by_identity.insert(
            (identity.namespace.clone(), identity.name.clone()),
            flat.name.clone(),
        );
        self.schemas
            .insert(flat.name.clone(), flat.parameters.clone());
        self.by_flat.insert(flat.name.clone(), identity);
        self.flat.push(flat);
        Ok(())
    }

    fn add(&mut self, tool: &Tool, namespace: Option<&str>) -> Result<(), ProxyError> {
        let cache = tool.ext.get("anthropic:cache_control").cloned();
        match &tool.kind {
            ToolKind::Function => {
                let name = match namespace {
                    Some(namespace) => flat_name(namespace, &tool.name),
                    None => tool.name.clone(),
                };
                self.insert(
                    FlatTool {
                        name,
                        description: tool.description.clone(),
                        parameters: object_schema(tool.parameters.as_ref()),
                        strict: tool.strict,
                        cache,
                    },
                    ToolIdentity {
                        name: tool.name.clone(),
                        namespace: namespace.map(str::to_string),
                        kind: CallKind::Function,
                    },
                )
            }
            ToolKind::Custom { .. } => {
                let mut definition = json!({"type": "custom", "name": tool.name});
                if let Some(description) = &tool.description {
                    definition["description"] = json!(description);
                }
                if let ToolKind::Custom { format: Some(format) } = &tool.kind {
                    definition["format"] = format.clone();
                }
                let description = format!(
                    "{CUSTOM_METADATA_HEADING}\n```json\n{}\n```",
                    canonical_json_string(&definition)
                );
                self.insert(
                    FlatTool {
                        name: tool.name.clone(),
                        description: Some(description),
                        parameters: json!({
                            "type": "object",
                            "properties": {CUSTOM_INPUT_FIELD: {"type": "string", "description": CUSTOM_INPUT_DESCRIPTION}},
                            "required": [CUSTOM_INPUT_FIELD]
                        }),
                        strict: None,
                        cache,
                    },
                    ToolIdentity {
                        name: tool.name.clone(),
                        namespace: None,
                        kind: CallKind::Custom,
                    },
                )
            }
            ToolKind::Namespace { tools } => {
                for child in tools {
                    match child.kind {
                        ToolKind::Function => self.add(child, Some(&tool.name))?,
                        _ => {
                            return Err(ProxyError::InvalidRequest(crate::t!(
                                format!(
                                    "namespace {:?} contains tool {:?} of a kind that cannot be converted",
                                    tool.name, child.name
                                ),
                                format!("命名空间 {:?} 中的工具 {:?} 类型无法转换", tool.name, child.name)
                            )))
                        }
                    }
                }
                Ok(())
            }
            ToolKind::Native { value, .. }
                if value.get("type").and_then(Value::as_str) == Some(TOOL_SEARCH_NAME) =>
            {
                self.insert(
                    FlatTool {
                        name: TOOL_SEARCH_NAME.into(),
                        description: Some("Search and load Codex tools, plugins, connectors, and MCP namespaces for the current task.".into()),
                        parameters: json!({
                            "type": "object",
                            "properties": {
                                "query": {"type": "string", "description": "Search query for tools or connectors to load."},
                                "limit": {"type": "integer", "description": "Maximum number of tool groups to return."}
                            },
                            "required": ["query"]
                        }),
                        strict: None,
                        cache,
                    },
                    ToolIdentity {
                        name: TOOL_SEARCH_NAME.into(),
                        namespace: None,
                        kind: CallKind::ToolSearch,
                    },
                )
            }
            ToolKind::Native { .. } => Ok(()),
        }
    }

    /// Adds tools declared inside the input (`tool_search_output`,
    /// `additional_tools`), after the top-level ones.
    pub fn add_declared(&mut self, tools: &[Tool]) -> Result<(), ProxyError> {
        for tool in tools {
            self.add(tool, None)?;
        }
        Ok(())
    }

    /// The client identity behind a flat name the upstream used.
    pub fn restore(&self, flat: &str) -> Option<&ToolIdentity> {
        self.by_flat.get(flat)
    }

    /// The flat name for a call the client made.
    pub fn flat_for(&self, name: &str, namespace: Option<&str>, kind: &CallKind) -> String {
        if *kind == CallKind::ToolSearch {
            return TOOL_SEARCH_NAME.into();
        }
        match namespace.filter(|ns| !ns.is_empty()) {
            Some(namespace) => self
                .flat_by_identity
                .get(&(Some(namespace.to_string()), name.to_string()))
                .cloned()
                .unwrap_or_else(|| flat_name(namespace, name)),
            None => name.to_string(),
        }
    }
}

/// A call as the upstream named it, restored to the client's identity:
/// `(name, namespace, kind, arguments)`.
pub fn restore_call(
    registry: &ToolRegistry,
    flat: &str,
    arguments: &str,
) -> (String, Option<String>, CallKind, String) {
    match registry.restore(flat) {
        Some(identity) => {
            let arguments = match identity.kind {
                CallKind::Custom => custom_input(arguments),
                CallKind::ToolSearch => {
                    if arguments.trim().is_empty() {
                        "{}".into()
                    } else {
                        match serde_json::from_str::<Value>(arguments) {
                            Ok(value @ Value::Object(_)) => canonical_json_string(&value),
                            _ => canonical_json_string(&json!({"query": arguments})),
                        }
                    }
                }
                CallKind::Function => arguments.to_string(),
            };
            (
                identity.name.clone(),
                identity.namespace.clone(),
                identity.kind.clone(),
                arguments,
            )
        }
        None => (
            flat.to_string(),
            None,
            CallKind::Function,
            arguments.to_string(),
        ),
    }
}

/// The raw input of a custom tool from `{"input": "…"}` arguments.
pub fn custom_input(arguments: &str) -> String {
    if arguments.trim().is_empty() {
        return String::new();
    }
    match serde_json::from_str::<Value>(arguments) {
        Ok(Value::Object(object)) => object
            .get(CUSTOM_INPUT_FIELD)
            .and_then(Value::as_str)
            .unwrap_or(arguments)
            .to_string(),
        _ => arguments.to_string(),
    }
}
