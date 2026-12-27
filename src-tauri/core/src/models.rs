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
    /// Total, Bought and Left at the top of this potli's gallery.
    pub show_totals: bool,
    /// Encrypted: its items open only after a fingerprint or the passphrase.
    pub locked: bool,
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
    pub kind: Kind,
    /// Empty for photos and notes.
    pub url: String,
    pub title: Option<String>,
    pub note: Option<String>,
    pub price: Option<String>,
    pub done: bool,
    pub position: i64,
    pub created_at: i64,
    pub group_id: Option<i64>,
    /// When the price was last set, so a stale price can say how old it is.
    pub price_at: Option<i64>,
    /// A preview picture is saved; fetch it separately, it is not in this struct.
    pub has_image: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLink {
    pub potli_id: i64,
    /// Older callers send no kind: they mean a link.
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub group_id: Option<i64>,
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
    /// Must belong to `potli_id`; None leaves the link ungrouped.
    #[serde(default)]
    pub group_id: Option<i64>,
    pub url: String,
    pub title: Option<String>,
    pub note: Option<String>,
    pub price: Option<String>,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: i64,
    pub potli_id: i64,
    pub name: String,
    pub position: i64,
    pub collapsed: bool,
    pub created_at: i64,
}

/// One section of a potli in display order: ungrouped links use `group_id: None`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub group_id: Option<i64>,
    pub link_ids: Vec<i64>,
}

/// What an item in a potli is. Fixed when it is made; editing keeps it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Link,
    /// A picture from the phone; `title` is its caption.
    Photo,
    /// Plain text; `title` and `note` (the text). Never priced.
    Note,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Link => "link",
            Kind::Photo => "photo",
            Kind::Note => "note",
        }
    }
}

impl rusqlite::types::ToSql for Kind {
    fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl rusqlite::types::FromSql for Kind {
    fn column_result(v: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        match v.as_str()? {
            "link" => Ok(Kind::Link),
            "photo" => Ok(Kind::Photo),
            "note" => Ok(Kind::Note),
            _ => Err(rusqlite::types::FromSqlError::InvalidType),
        }
    }
}

/// Sums for a potli, or one group tab of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub total: f64,
    pub bought: f64,
    pub left: f64,
}
