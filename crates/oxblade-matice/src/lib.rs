//! Rust port of genl/matice: use your Laravel translations in JavaScript, with an @translations directive for oxblade, a generated JavaScript file, and the matice npm package's trans, __ and transChoice helpers.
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
