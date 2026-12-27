//! The share format in README.md: plain text out, plain text back in.
//! Pure text work: this module knows nothing about the database.

pub mod export;
pub mod parse;

/// One heading's worth of links, in display order. `group: None` is the
/// part of a potli that sits above every group.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextSection {
    pub group: Option<String>,
    pub links: Vec<TextLink>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextLink {
    pub url: String,
    pub title: Option<String>,
    /// Plain decimal, as stored.
    pub price: Option<String>,
    pub note: Option<String>,
}
