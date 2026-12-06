//! The parameters of `generate()` and `@translations`: which locales, which namespaces, and the
//! output flags.

/// Which locales to load. PHP: the `string|string[]|null $locales` parameter of `generate()`.
///
/// ```
/// use oxblade_matice::Locales;
///
/// assert_eq!(Locales::from(" en, fr "), Locales::List(vec!["en".into(), "fr".into()]));
/// assert_eq!(Locales::from(" , "), Locales::All);
/// assert_eq!(Locales::from(["de", "fr"]), Locales::List(vec!["de".into(), "fr".into()]));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Locales {
    /// Every locale in the lang directory. PHP: `null`, an empty string or an empty array.
    #[default]
    All,
    /// These locales, in this order. PHP: an array, or a comma-separated string.
    List(Vec<String>),
}

impl Locales {
    /// PHP: a string loses every whitespace character and is split on commas; empty parts go.
    pub fn parse(text: &str) -> Self {
        let cleaned: String = text
            .chars()
            .filter(|character| !is_php_space(*character))
            .collect();
        let locales: Vec<String> = cleaned
            .split(',')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        if locales.is_empty() {
            Self::All
        } else {
            Self::List(locales)
        }
    }
}

fn is_php_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

impl From<&str> for Locales {
    fn from(text: &str) -> Self {
        Self::parse(text)
    }
}

impl From<String> for Locales {
    fn from(text: String) -> Self {
        Self::parse(&text)
    }
}

impl From<Vec<String>> for Locales {
    fn from(locales: Vec<String>) -> Self {
        Self::List(locales)
    }
}

impl From<&[&str]> for Locales {
    fn from(locales: &[&str]) -> Self {
        Self::List(locales.iter().map(|locale| (*locale).to_owned()).collect())
    }
}

impl<const N: usize> From<[&str; N]> for Locales {
    fn from(locales: [&str; N]) -> Self {
        Self::from(&locales[..])
    }
}

/// The per-call `only` and `except` filters. PHP: the `$options` array of `@translations` and of
/// `generateFromBlade()`, `['only' => […], 'except' => […]]`.
///
/// A key that is set replaces the config value for that call, even with an empty list, as PHP's
/// `array_key_exists` decides. Namespaces are paths under the lang directory (`en/auth`), or short
/// names (`auth`) that count for every loaded locale. A namespace that is both included and
/// excluded is excluded.
///
/// ```
/// use oxblade_matice::Restrictions;
///
/// let restrictions = Restrictions::new().only(["auth", "en/passwords"]);
/// assert!(!restrictions.is_empty());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restrictions {
    only: Option<Vec<String>>,
    except: Option<Vec<String>>,
    /// The options PHP received had keys other than `only` and `except`: they filter nothing, but
    /// they are why a shared generated file cannot be used for that page.
    other: bool,
}

impl Restrictions {
    /// No filter for this call: the config's `only` and `except` apply. PHP: `[]`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Export only these namespaces. PHP: `['only' => …]`.
    pub fn only(self, namespaces: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            only: Some(texts(namespaces)),
            ..self
        }
    }

    /// Never export these namespaces. PHP: `['except' => …]`.
    pub fn except(self, namespaces: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            except: Some(texts(namespaces)),
            ..self
        }
    }

    /// Whether no filter was set. PHP: `$options === []`. `@translations` does not use the
    /// generated file when this is false.
    pub fn is_empty(&self) -> bool {
        self.only.is_none() && self.except.is_none() && !self.other
    }

    /// Options with keys other than `only` and `except`, on top of the filters already set.
    pub(crate) fn then_other(self) -> Self {
        Self { other: true, ..self }
    }

    /// `only`, when the call sets it.
    pub(crate) fn only_namespaces(&self) -> Option<&[String]> {
        self.only.as_deref()
    }

    /// `except`, when the call sets it.
    pub(crate) fn except_namespaces(&self) -> Option<&[String]> {
        self.except.as_deref()
    }
}

fn texts(namespaces: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    namespaces
        .into_iter()
        .map(|namespace| namespace.as_ref().to_owned())
        .collect()
}

/// The flags of `generate()`. PHP: its `$wrapInHtml`, `$useCache`, `$hasExport` and `$options`.
///
/// ```
/// use oxblade_matice::{GenerateOptions, Restrictions};
///
/// let options = GenerateOptions::new()
///     .wrap_in_html(false)
///     .has_export(false)
///     .restrictions(Restrictions::new().except(["admin"]));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GenerateOptions {
    wrap_in_html: bool,
    use_cache: bool,
    has_export: bool,
    restrictions: Restrictions,
}

impl GenerateOptions {
    /// PHP's defaults: wrapped in HTML, no cache, the export statement, no per-call filter.
    pub fn new() -> Self {
        Self {
            wrap_in_html: true,
            use_cache: false,
            has_export: true,
            restrictions: Restrictions::new(),
        }
    }

    /// Wrap the object in `<script id="matice-translations">`. PHP: `$wrapInHtml`, `true`.
    pub fn wrap_in_html(mut self, wrap: bool) -> Self {
        self.wrap_in_html = wrap;
        self
    }

    /// Read the generated file when it exists. PHP: `$useCache`, `false`. It needs the HTML
    /// wrapper: without it, [`Error::CacheWithoutHtml`](crate::Error::CacheWithoutHtml).
    pub fn use_cache(mut self, use_cache: bool) -> Self {
        self.use_cache = use_cache;
        self
    }

    /// End an object that is not wrapped in HTML with `export {Matice}`. PHP: `$hasExport`, `true`.
    pub fn has_export(mut self, has_export: bool) -> Self {
        self.has_export = has_export;
        self
    }

    /// The per-call filters. PHP: `$options`.
    pub fn restrictions(mut self, restrictions: Restrictions) -> Self {
        self.restrictions = restrictions;
        self
    }

    /// Whether the output is wrapped in HTML.
    pub(crate) fn wraps_html(&self) -> bool {
        self.wrap_in_html
    }

    /// Whether the generated file is read when it exists.
    pub(crate) fn reads_cache(&self) -> bool {
        self.use_cache
    }

    /// Whether an unwrapped object ends with the export statement.
    pub(crate) fn exports(&self) -> bool {
        self.has_export
    }

    /// The per-call filters.
    pub(crate) fn filters(&self) -> &Restrictions {
        &self.restrictions
    }
}

impl Default for GenerateOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Restrictions> for GenerateOptions {
    fn from(restrictions: Restrictions) -> Self {
        Self::new().restrictions(restrictions)
    }
}

/// PHP's `==` between two strings: the same text, or two numeric strings with the same value
/// (`"1"` and `"1.0"`, `"123"` and `"0123"`). `generate()` keeps the first of equal locales.
pub(crate) fn php_loose_eq(first: &str, second: &str) -> bool {
    first == second
        || match (numeric(first), numeric(second)) {
            (Some(Number::Int(first)), Some(Number::Int(second))) => first == second,
            (Some(first), Some(second)) => first.to_f64() == second.to_f64(),
            _ => false,
        }
}

#[derive(Clone, Copy)]
enum Number {
    Int(i128),
    Float(f64),
}

impl Number {
    fn to_f64(self) -> f64 {
        match self {
            Self::Int(int) => int as f64,
            Self::Float(float) => float,
        }
    }
}

/// A PHP numeric string: optional whitespace, a sign, digits with an optional fraction or
/// exponent, optional whitespace.
fn numeric(text: &str) -> Option<Number> {
    let body = text.trim_matches(is_php_space);
    let unsigned = body.strip_prefix(['+', '-']).unwrap_or(body);
    let (mantissa, exponent) = unsigned
        .split_once(['e', 'E'])
        .map_or((unsigned, None), |(mantissa, exponent)| {
            (mantissa, Some(exponent))
        });
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(whole) && !digits(fraction) {
        return None;
    }
    if let Some(exponent) = exponent
        && !digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))
    {
        return None;
    }
    if fraction.is_empty() && exponent.is_none() {
        return body.parse().ok().map(Number::Int);
    }
    body.parse::<f64>().ok().map(Number::Float)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_split_like_php() {
        assert_eq!(
            Locales::parse("  en ,\n\tfr  "),
            Locales::List(vec!["en".into(), "fr".into()])
        );
        assert_eq!(
            Locales::parse("fr,de"),
            Locales::List(vec!["fr".into(), "de".into()])
        );
        assert_eq!(Locales::parse(""), Locales::All);
        assert_eq!(Locales::parse(" , , "), Locales::All);
    }

    #[test]
    fn restrictions_track_which_keys_are_set() {
        let namespaces = |list: Option<&[String]>| list.map(<[String]>::to_vec);
        assert!(Restrictions::new().is_empty());
        let set_to_nothing = Restrictions::new().only(Vec::<String>::new());
        assert!(!set_to_nothing.is_empty());
        assert_eq!(namespaces(set_to_nothing.only_namespaces()), Some(Vec::new()));
        assert!(set_to_nothing.except_namespaces().is_none());
        assert!(!Restrictions::new().then_other().is_empty());
        let both = Restrictions::new().only(["auth"]).except(["a", "b"]);
        assert_eq!(namespaces(both.only_namespaces()), Some(vec!["auth".into()]));
        assert_eq!(
            namespaces(both.except_namespaces()),
            Some(vec!["a".into(), "b".into()])
        );
    }

    #[test]
    fn options_default_to_php_s() {
        let options = GenerateOptions::new();
        assert_eq!(
            options,
            GenerateOptions::from(Restrictions::new().only(["auth"])).restrictions(Restrictions::new())
        );
        assert_eq!(GenerateOptions::default(), options);
        assert_ne!(options.clone().use_cache(true), options);
        assert_ne!(options.clone().wrap_in_html(false), options);
        assert_ne!(options.clone().has_export(false), options);
    }

    #[test]
    fn loose_equality_follows_php() {
        for (first, second) in [
            ("en", "en"),
            ("1", "1.0"),
            ("123", "0123"),
            ("1e3", "1000"),
            (" 1", "1"),
            ("-0", "0"),
        ] {
            assert!(php_loose_eq(first, second), "{first} == {second}");
        }
        for (first, second) in [("en", "fr"), ("abc", "0"), ("1", "abc"), ("", "0"), ("1", "")] {
            assert!(!php_loose_eq(first, second), "{first} != {second}");
        }
    }
}
