//! Reasoning control (R1, R2, R7): one effort scale in the IR, mapped to what
//! the upstream dialect declares. Nothing is sent to a dialect that declares
//! nothing (D-3).

use serde_json::{json, Value};

use super::ir::{Item, Opaque, ReasoningRequest, Request};
use crate::domain::{DialectCaps, EffortParam, EffortValues, ThinkingParam};
use crate::proxy::error::ProxyError;
use crate::proxy::thinking_optimizer;

pub fn is_off(effort: &str) -> bool {
    matches!(
        effort.trim().to_ascii_lowercase().as_str(),
        "none" | "off" | "disabled"
    )
}

/// Anthropic budget → effort (R1).
pub fn effort_from_budget(budget: Option<u64>) -> &'static str {
    match budget {
        Some(budget) if budget < 4_000 => "low",
        Some(budget) if budget < 16_000 => "medium",
        _ => "high",
    }
}

/// Effort → Anthropic budget (R1).
pub fn budget_from_effort(effort: &str) -> Option<u64> {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => Some(2048),
        "medium" => Some(8192),
        "high" => Some(16384),
        "xhigh" | "max" => Some(24576),
        _ => None,
    }
}

/// Effort → Anthropic `output_config.effort` for adaptive models.
fn adaptive_effort(effort: &str) -> Option<&'static str> {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "max" => Some("max"),
        _ => None,
    }
}

/// Reads an Anthropic request's reasoning control.
pub fn from_anthropic(body: &Value) -> Option<ReasoningRequest> {
    if let Some(effort) = body
        .pointer("/output_config/effort")
        .and_then(Value::as_str)
    {
        let effort = match effort {
            "max" => "xhigh",
            other => other,
        };
        return Some(ReasoningRequest {
            effort: Some(effort.to_string()),
            ..ReasoningRequest::default()
        });
    }
    let thinking = body.get("thinking")?;
    match thinking.get("type").and_then(Value::as_str) {
        Some("adaptive") => Some(ReasoningRequest {
            effort: Some("xhigh".into()),
            ..ReasoningRequest::default()
        }),
        Some("enabled") => {
            let budget = thinking.get("budget_tokens").and_then(Value::as_u64);
            Some(ReasoningRequest {
                effort: Some(effort_from_budget(budget).into()),
                budget_tokens: budget,
                ..ReasoningRequest::default()
            })
        }
        Some("disabled") => Some(ReasoningRequest {
            disabled: true,
            ..ReasoningRequest::default()
        }),
        _ => None,
    }
}

/// Reads a Responses/Chat style `{effort}` or bare effort string.
pub fn from_effort(effort: Option<&str>, present: bool) -> Option<ReasoningRequest> {
    match effort {
        Some(effort) if is_off(effort) => Some(ReasoningRequest {
            effort: Some(effort.trim().to_ascii_lowercase()),
            disabled: true,
            ..ReasoningRequest::default()
        }),
        Some(effort) => Some(ReasoningRequest {
            effort: Some(effort.trim().to_ascii_lowercase()),
            ..ReasoningRequest::default()
        }),
        None if present => Some(ReasoningRequest::default()),
        None => None,
    }
}

fn map_effort<'a>(
    effort: &str,
    values: EffortValues,
    levels: Option<&'a [String]>,
) -> Option<String> {
    let effort = effort.trim().to_ascii_lowercase();
    if is_off(&effort) {
        return None;
    }
    let mapped: Option<&str> = match values {
        EffortValues::DeepSeek => Some(match effort.as_str() {
            "max" | "xhigh" => "max",
            _ => "high",
        }),
        EffortValues::LowHigh => Some(match effort.as_str() {
            "minimal" | "low" => "low",
            _ => "high",
        }),
        EffortValues::OpenRouter => match effort.as_str() {
            "max" | "xhigh" => Some("xhigh"),
            "high" => Some("high"),
            "medium" => Some("medium"),
            "low" => Some("low"),
            "minimal" => Some("minimal"),
            _ => None,
        },
        EffortValues::Catalog => {
            let levels = levels?;
            let requested = rank(&effort)?;
            return levels
                .iter()
                .filter_map(|level| rank(level).map(|r| (r, level)))
                .filter(|(r, _)| *r >= requested)
                .min_by_key(|(r, _)| *r)
                .or_else(|| {
                    levels
                        .iter()
                        .filter_map(|level| rank(level).map(|r| (r, level)))
                        .max_by_key(|(r, _)| *r)
                })
                .map(|(_, level)| level.clone());
        }
        EffortValues::Standard => match effort.as_str() {
            "minimal" | "low" | "medium" | "high" | "xhigh" | "max" => Some(effort.as_str()),
            _ => None,
        },
    };
    mapped.map(str::to_string)
}

fn rank(level: &str) -> Option<u8> {
    match level.trim().to_ascii_lowercase().as_str() {
        "minimal" => Some(0),
        "low" => Some(1),
        "medium" => Some(2),
        "high" => Some(3),
        "xhigh" => Some(4),
        "max" => Some(5),
        _ => None,
    }
}

/// Applies reasoning control to a Chat body (R7).
pub fn apply_chat(
    result: &mut Value,
    request: &Request,
    caps: &DialectCaps,
    levels: Option<&[String]>,
) {
    let Some(reasoning) = &request.reasoning else {
        return;
    };
    let control = caps.reasoning;
    let enabled = !reasoning.disabled;
    let supports_effort = control.effort != EffortParam::None;
    match control.thinking {
        ThinkingParam::ThinkingObject => {
            result["thinking"] = json!({"type": if enabled { "enabled" } else { "disabled" }});
        }
        ThinkingParam::EnableThinking => result["enable_thinking"] = json!(enabled),
        ThinkingParam::ReasoningSplit => result["reasoning_split"] = json!(enabled),
        ThinkingParam::None | ThinkingParam::Native => {}
    }
    if !enabled {
        if control.effort == EffortParam::ReasoningObject {
            result["reasoning"] = json!({"effort": "none"});
        }
        return;
    }
    if !supports_effort {
        return;
    }
    let Some(effort) = reasoning.effort.as_deref() else {
        return;
    };
    let Some(mapped) = map_effort(effort, control.values, levels) else {
        return;
    };
    match control.effort {
        EffortParam::ReasoningEffort | EffortParam::Native => {
            result["reasoning_effort"] = json!(mapped)
        }
        EffortParam::ReasoningObject => result["reasoning"] = json!({"effort": mapped}),
        EffortParam::None => {}
    }
}

/// Applies reasoning control to a Responses body.
pub fn apply_responses(result: &mut Value, request: &Request, caps: &DialectCaps) {
    let Some(reasoning) = &request.reasoning else {
        return;
    };
    if caps.reasoning.effort == EffortParam::None {
        return;
    }
    let mut object = serde_json::Map::new();
    if reasoning.disabled {
        object.insert("effort".into(), json!("none"));
    } else if let Some(effort) = reasoning
        .effort
        .as_deref()
        .and_then(|effort| map_effort(effort, caps.reasoning.values, None))
    {
        object.insert("effort".into(), json!(effort));
    } else if reasoning.effort.is_none() {
        object.insert(
            "effort".into(),
            json!(effort_from_budget(reasoning.budget_tokens)),
        );
    }
    if let Some(summary) = &reasoning.summary {
        object.insert("summary".into(), json!(summary));
    }
    if !object.is_empty() {
        result["reasoning"] = Value::Object(object);
    }
}

/// Whether the request ends in a state where Anthropic accepts thinking (R3):
/// a tool-result continuation needs its paired call turn to carry signed
/// thinking and every result to answer that turn.
pub fn anthropic_history_allows_thinking(items: &[Item]) -> bool {
    let Some(last_assistant) = items
        .iter()
        .rposition(|item| item.role() == super::ir::Role::Assistant)
    else {
        return true;
    };
    let tail = &items[last_assistant + 1..];
    let results: Vec<&str> = tail
        .iter()
        .filter_map(|item| match item {
            Item::Output { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    if results.is_empty() {
        return true;
    }
    // The paired turn: contiguous assistant-side items ending at last_assistant.
    let mut start = last_assistant;
    while start > 0 && items[start - 1].role() == super::ir::Role::Assistant {
        start -= 1;
    }
    let turn = &items[start..=last_assistant];
    let signed = turn.iter().any(|item| {
        matches!(
            item,
            Item::Reasoning {
                opaque: Some(Opaque::AnthropicSignature(_) | Opaque::AnthropicRedacted(_)),
                ..
            }
        )
    });
    if !signed {
        return false;
    }
    let calls: Vec<&str> = turn
        .iter()
        .filter_map(|item| match item {
            Item::Call { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    results.iter().all(|id| calls.contains(id))
}

/// Sets Anthropic thinking and `max_tokens` (R2). Returns whether thinking is
/// on.
pub fn apply_anthropic(
    result: &mut Value,
    model: &str,
    reasoning: Option<&ReasoningRequest>,
    max_tokens: u64,
    history_allows_thinking: bool,
) -> Result<bool, ProxyError> {
    let effort = reasoning.and_then(|r| {
        r.effort.clone().or_else(|| {
            r.budget_tokens
                .map(|b| effort_from_budget(Some(b)).to_string())
        })
    });
    let effort = effort.as_deref();
    let disabled = reasoning.is_some_and(|r| r.disabled);
    let adaptive_model = thinking_optimizer::uses_adaptive_thinking(model);
    let adaptive_by_default = thinking_optimizer::adaptive_thinking_is_default(model);
    let cannot_disable = thinking_optimizer::thinking_cannot_be_disabled(model);
    let mut enabled = false;
    let mut budget = reasoning
        .and_then(|r| r.budget_tokens)
        .or_else(|| effort.and_then(budget_from_effort))
        .unwrap_or(0);
    if disabled {
        budget = 0;
    }
    let adaptive_should_think =
        adaptive_model && (adaptive_by_default || effort.and_then(adaptive_effort).is_some());

    if !history_allows_thinking {
        if cannot_disable {
            return Err(ProxyError::InvalidRequest(
                "Anthropic model requires thinking, but the tool history has no signed thinking block to replay"
                    .into(),
            ));
        }
        if adaptive_should_think {
            result["thinking"] = json!({"type": "disabled"});
        }
    } else if adaptive_should_think && (!disabled || cannot_disable) {
        enabled = true;
        result["thinking"] = json!({"type": "adaptive"});
        if let Some(level) = effort.filter(|_| !disabled).and_then(adaptive_effort) {
            result["output_config"] = json!({"effort": level});
        } else if disabled && cannot_disable {
            result["output_config"] = json!({"effort": "low"});
        }
    } else if disabled {
        result["thinking"] = json!({"type": "disabled"});
    } else if budget > 0 {
        enabled = true;
        budget = budget.min(max_tokens / 2);
        if budget < 1024 {
            enabled = false;
        }
    }
    result["max_tokens"] = json!(max_tokens);
    if enabled && !adaptive_model {
        result["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
    }
    Ok(enabled)
}

/// Anthropic rejects thinking with a forced tool choice (R2).
pub fn anthropic_forced_tool(result: &mut Value, model: &str) -> Result<(), ProxyError> {
    if thinking_optimizer::thinking_cannot_be_disabled(model) {
        return Err(ProxyError::InvalidRequest(
            "Anthropic model requires adaptive thinking and cannot honor a forced tool_choice"
                .into(),
        ));
    }
    result["thinking"] = json!({"type": "disabled"});
    if let Some(object) = result.as_object_mut() {
        object.remove("output_config");
    }
    Ok(())
}
