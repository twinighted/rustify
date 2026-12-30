//! Android keeps the saved shortcut preferences only so existing settings files still round-trip.
//! The phone has no global hotkeys or keyboard shortcut settings.
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Shortcuts(BTreeMap<String, String>);
