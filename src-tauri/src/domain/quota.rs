use serde::{Deserialize, Serialize};

use super::OAuthKind;
use crate::provider::UsageScript;

/// Vendors whose balance or coding-plan quota has a known query.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaVendor {
    DeepSeek,
    Kimi,
    Glm,
    MiniMax,
    SiliconFlow,
    OpenRouter,
    StepFun,
    Volcengine,
    Bailian,
}

/// How a provider's remaining quota is queried. Bound to the provider, not to
/// an app or dialect.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QuotaSource {
    #[default]
    None,
    /// The subscription's own usage windows (5-hour, weekly…).
    Subscription { kind: OAuthKind },
    /// A prepaid balance.
    Balance { vendor: QuotaVendor },
    /// A coding plan's credits or windows.
    CodingPlan { vendor: QuotaVendor },
    /// A user script.
    Script { script: Box<UsageScript> },
}
