//! Raw bytes many properties can hold between them.

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// The bytes of a [`Variant::Unknown`](super::Variant::Unknown). A clone
/// shares them: a map's unions are thousands of copies of a few shapes, and
/// each copy names the same mesh, in every DOM made from the place.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Blob(Arc<[u8]>);

impl Blob {
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Whether both are the same bytes in memory, not only equal ones.
    pub fn shares(&self, other: &Blob) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Default for Blob {
    fn default() -> Self {
        Blob(Arc::from([]))
    }
}

impl Deref for Blob {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for Blob {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for Blob {
    fn from(bytes: Vec<u8>) -> Self {
        Blob(bytes.into())
    }
}

impl From<&[u8]> for Blob {
    fn from(bytes: &[u8]) -> Self {
        Blob(bytes.into())
    }
}

impl fmt::Debug for Blob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
