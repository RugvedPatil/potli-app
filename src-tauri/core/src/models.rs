use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Potli {
    pub id: i64,
    pub name: String,
    pub emoji: Option<String>,
    pub color: Option<String>,
    pub position: i64,
    pub created_at: i64,
    pub link_count: i64,
    /// Sum of prices in this potli, and of those marked done.
    pub total: f64,
    pub bought: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPotli {
    pub name: String,
    pub emoji: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: i64,
    pub potli_id: i64,
    pub url: String,
    pub title: Option<String>,
    pub note: Option<String>,
    pub price: Option<String>,
    pub done: bool,
    pub position: i64,
    pub created_at: i64,
    /// A preview picture is saved; fetch it separately, it is not in this struct.
    pub has_image: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLink {
    pub potli_id: i64,
    pub url: String,
    pub title: Option<String>,
    pub note: Option<String>,
    pub price: Option<String>,
}

/// Full replacement of a link's editable fields. Changing `potli_id` moves it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkUpdate {
    pub potli_id: i64,
    pub url: String,
    pub title: Option<String>,
    pub note: Option<String>,
    pub price: Option<String>,
    pub done: bool,
}
