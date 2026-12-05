//! Rust port of genl/matice: Laravel translations for JavaScript, from an @translations directive for oxblade or a generated file.
//!
//! Upstream: <https://github.com/GENL/matice>
//!
//! ```
//! assert_eq!(oxblade_matice::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!oxblade_matice::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
