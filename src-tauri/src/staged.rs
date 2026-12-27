//! Pictures waiting for a link: fetched from a page or picked by the user
//! before the link is saved. Kept in memory, a few at a time, so a closed
//! form leaves nothing behind.

use std::collections::VecDeque;
use std::sync::Mutex;

use potli_core::Error;
use potli_core::preview::store::checked;

/// Enough for a page's pictures plus a couple of picks.
const KEEP: usize = 12;

#[derive(Default)]
pub struct Staged(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    next: u32,
    items: VecDeque<(u32, Vec<u8>)>,
}

impl Staged {
    /// Stores a picture after checking it, and returns its id.
    pub fn put(&self, bytes: Vec<u8>) -> Result<u32, Error> {
        if checked(&bytes).is_none() {
            return Err(Error::Invalid(
                "That picture is not a JPEG, PNG, GIF or WebP under 1 MB".into(),
            ));
        }
        let mut s = self.lock()?;
        s.next = s.next.wrapping_add(1);
        let id = s.next;
        s.items.push_back((id, bytes));
        while s.items.len() > KEEP {
            s.items.pop_front();
        }
        Ok(id)
    }

    pub fn get(&self, id: u32) -> Result<Vec<u8>, Error> {
        self.lock()?
            .items
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, b)| b.clone())
            .ok_or(Error::NotFound)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Inner>, Error> {
        self.0
            .lock()
            .map_err(|_| Error::Internal("picture lock poisoned".into()))
    }
}
