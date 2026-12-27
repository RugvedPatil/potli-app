//! Link previews: the only part of Potli allowed to use the network
//! (CLAUDE.md section 5). Split so each piece is testable on its own:
//! `parse` reads HTML, `net` judges addresses, `image` checks pictures,
//! `store` saves results. The network fetch itself lives in `fetch`.

pub mod fetch;
pub mod image;
pub mod net;
pub mod parse;
pub mod store;
