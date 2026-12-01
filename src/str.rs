//! A validated, allocation-free resource name used as a key in the RSTB name map.
//!
//! `ResourceName` stores up to 127 bytes inline using [`arrayvec::ArrayString`].
//! Copying a `ResourceName` does not allocate. The 128-byte on-disk field needs
//! one byte for the NUL terminator, so names are limited to 127 bytes.

use core::{borrow::Borrow, error::Error, fmt, str};

use arrayvec::ArrayString;

pub(crate) const MAX_NAME_LEN: usize = 127;

/// Error constructing a [`ResourceName`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// The name was empty.
    Empty,
    /// The name exceeded 127 bytes.
    TooLong,
    /// The name contained a NUL byte.
    ContainsNul,
    /// The name was not valid UTF-8.
    InvalidUtf8,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NameError::Empty => f.write_str("name is empty"),
            NameError::TooLong => f.write_str("name exceeds 127 bytes"),
            NameError::ContainsNul => f.write_str("name contains NUL byte"),
            NameError::InvalidUtf8 => f.write_str("name is not valid UTF-8"),
        }
    }
}

impl Error for NameError {}

/// A validated resource name stored inline without allocation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceName {
    inner: ArrayString<MAX_NAME_LEN>,
}

impl ResourceName {
    /// Create a new validated name from a string slice.
    ///
    /// Returns an error if the name is empty, longer than 127 bytes,
    /// or contains a NUL byte.
    pub fn new(string: &str) -> Result<Self, NameError> {
        let bytes = string.as_bytes();
        if bytes.is_empty() {
            return Err(NameError::Empty);
        }
        if bytes.len() > MAX_NAME_LEN {
            return Err(NameError::TooLong);
        }
        if bytes.contains(&0) {
            return Err(NameError::ContainsNul);
        }
        let mut inner = ArrayString::new();
        inner.push_str(string);
        Ok(Self { inner })
    }

    /// Returns the name as a string slice.
    pub fn as_str(&self) -> &str {
        self.inner.as_str()
    }

    /// Returns the name as a byte slice.
    pub fn as_bytes(&self) -> &[u8] {
        self.inner.as_bytes()
    }

    /// Returns the length of the name in bytes.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns true if the name is empty. Always false for a valid name.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns the CRC32 checksum of the name.
    pub fn crc(&self) -> u32 {
        crate::CRC32.checksum(self.as_bytes())
    }
}

impl fmt::Debug for ResourceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResourceName")
            .field("name", &self.as_str())
            .finish()
    }
}

impl fmt::Display for ResourceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl AsRef<str> for ResourceName {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<[u8]> for ResourceName {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl Borrow<str> for ResourceName {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl<'a> TryFrom<&'a str> for ResourceName {
    type Error = NameError;

    fn try_from(string: &'a str) -> Result<Self, Self::Error> {
        Self::new(string)
    }
}

#[cfg(feature = "json")]
impl serde::Serialize for ResourceName {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

#[cfg(feature = "json")]
impl<'de> serde::Deserialize<'de> for ResourceName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::Error as _;

        let string = <alloc::string::String as serde::Deserialize>::deserialize(deserializer)?;
        Self::new(&string).map_err(D::Error::custom)
    }
}
