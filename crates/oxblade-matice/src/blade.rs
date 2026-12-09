//! `@translations` for an oxblade environment.
//!
//! PHP: `Blade::directive('translations', …)` in `MaticeServiceProvider::boot()`. The directive
//! writes the `<script id="matice-translations">` element that [`Matice::generate_from_blade`]
//! builds, for the request's locale.
//!
//! [`Matice::generate_from_blade`]: crate::Matice::generate_from_blade

use std::sync::Arc;

use oxblade::check::Signature;
use oxblade::engine::EnvironmentBuilder;
use oxblade::error::{Error as BladeError, ErrorKind, Result as BladeResult};
use oxblade::loader::Loader;
use oxblade::shape::TypeDesc;
use oxblade::value::Value;

use crate::{Error, Locales, Matice, Restrictions, Result};

/// Registers `@translations`, with the argument types `blade:check` holds it to. The arguments
/// are the locales (a string or a list of strings, or nothing for every locale) and the per-call
/// restrictions: a map such as `{ only: ["auth"] }`, or the named arguments `only: […]` and
/// `except: […]`. A view data map works too.
///
/// ```no_run
/// # use std::sync::Arc;
/// # use oxblade::engine::Environment;
/// # use oxblade::loader::MemoryLoader;
/// # use oxblade_matice::{Matice, MaticeConfig, blade};
/// # fn main() -> oxblade::error::Result<()> {
/// let matice = Arc::new(Matice::new(MaticeConfig::new(std::path::Path::new("."))));
/// let environment = blade::register(
///     Environment::builder(
///         MemoryLoader::new().view("page", "@translations([\"en\"], only: [\"auth\"])"),
///     ),
///     matice,
/// )?
/// .build();
/// # let _ = environment;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// oxblade's error when a block directive already uses the name `translations`.
pub fn register<L: Loader>(
    builder: EnvironmentBuilder<L>,
    matice: Arc<Matice>,
) -> BladeResult<EnvironmentBuilder<L>> {
    builder.directive_fn_with_signature(
        "translations",
        move |args, out, context| {
            if context.plain_text() {
                return Err(invalid(
                    "@translations writes a script element and cannot be used in a plain-text view",
                ));
            }
            let labels: Vec<Option<&str>> = args.iter_labeled().map(|(label, _)| label).collect();
            let arguments = arguments(args.values(), &labels).map_err(|error| match error {
                Error::InvalidArgument(message) => invalid(&message),
                error => invalid(&error.to_string()),
            })?;
            let request = matice.in_locale(context.request().locale.as_deref().unwrap_or(matice.locale()));
            // PHP compiles the directive with the cache flag on in production, and writes the
            // generated file at compile time when it is missing, with the locale of the request
            // that compiled the view. oxblade has no compile hook: the first render that needs the
            // file writes it, with the application's locale: every request shares this file.
            let use_cache = request.config().use_generated_translations_file_in_prod
                && context.request().environment == "production";
            if use_cache {
                matice.ensure_generated_file();
            }
            let html = request
                .generate_from_blade(use_cache, arguments.locales, &arguments.restrictions)
                .map_err(|error| invalid(&error.to_string()))?;
            out.raw(&html)
        },
        signature(),
    )
}

/// What `blade:check` holds the arguments to: the locales, then the options. A named `only:` or
/// `except:` argument takes the next position and is a string or a list of strings.
fn signature() -> Signature {
    let list = || TypeDesc::List {
        element: Box::new(TypeDesc::String),
        length: None,
    };
    let map = || TypeDesc::Map {
        key: Box::new(TypeDesc::String),
        value: Box::new(TypeDesc::Any),
    };
    Signature {
        parameters: vec![
            TypeDesc::Option(Box::new(TypeDesc::Union(vec![TypeDesc::String, list(), map()]))),
            TypeDesc::Option(Box::new(TypeDesc::Union(vec![map(), list(), TypeDesc::String]))),
        ],
        variadic: Some(TypeDesc::Union(vec![list(), TypeDesc::String])),
        returns: TypeDesc::Null,
    }
}

fn invalid(message: &str) -> BladeError {
    BladeError::new(ErrorKind::Render, format!("@translations: {message}"), None)
}

/// What one `@translations` call asks for.
struct Arguments {
    locales: Locales,
    restrictions: Restrictions,
}

/// PHP: `generateFromBlade($useCache, $locales, $options)`. In oxblade, `None` is PHP's `null`, a
/// map literal or a named `only:`/`except:` argument is PHP's options array, and the PHP array
/// syntax `['only' => …]` does not compile.
fn arguments(values: &[Value<'_>], labels: &[Option<&str>]) -> Result<Arguments> {
    let mut locales: Option<Locales> = None;
    let mut restrictions = Restrictions::new();
    let mut options_seen = false;
    for (value, label) in values.iter().zip(labels) {
        match label {
            Some("only") if restrictions.only_namespaces().is_none() => {
                restrictions = restrictions.only(namespaces(value)?);
            }
            Some("except") if restrictions.except_namespaces().is_none() => {
                restrictions = restrictions.except(namespaces(value)?);
            }
            Some("only" | "except") => {
                return Err(Error::InvalidArgument("`only` or `except` is given twice".into()));
            }
            Some(other) => {
                return Err(Error::InvalidArgument(format!(
                    "`{other}` is not an argument; `only` and `except` are"
                )));
            }
            None => {
                if options_seen {
                    return Err(Error::InvalidArgument(
                        "the arguments are the locales and the options".into(),
                    ));
                }
                if is_map(value) {
                    if locales.is_none() {
                        return Err(Error::InvalidArgument(
                            "a map is the options; the locales come first".into(),
                        ));
                    }
                    restrictions = restrictions_from_map(value)?;
                    options_seen = true;
                } else if locales.is_some() {
                    return Err(Error::InvalidArgument(
                        "the second argument is the options, a map such as { only: [\"auth\"] }".into(),
                    ));
                } else {
                    locales = Some(locales_of(value)?);
                }
            }
        }
    }
    Ok(Arguments {
        locales: locales.unwrap_or(Locales::All),
        restrictions,
    })
}

/// PHP's `$locales`: `null` for every locale, a string that `generate()` splits, or an array of
/// locale names. Integers are PHP's array keys; anything else has no meaning.
fn locales_of(value: &Value<'_>) -> Result<Locales> {
    if is_null(value) {
        return Ok(Locales::All);
    }
    if let Some(text) = text(value) {
        return Ok(Locales::from(text));
    }
    if !is_list(value) {
        return Err(Error::InvalidArgument(
            "the locales are a string such as \"en, fr\" or a list of strings".into(),
        ));
    }
    let mut list = Vec::new();
    for (_, name) in entries(value)? {
        match text(&name).map(str::to_owned).or_else(|| integer(&name)) {
            Some(name) => list.push(name),
            None => return Err(Error::InvalidArgument("every locale is a string".into())),
        }
    }
    Ok(Locales::List(list))
}

/// PHP's `Arr::wrap($value)`: `null` is an empty list, a scalar is a list of one, a list is the
/// list. `(string) false` is empty and filters nothing; `(string) true` is `"1"`.
fn namespaces(value: &Value<'_>) -> Result<Vec<String>> {
    if is_null(value) {
        return Ok(Vec::new());
    }
    if let Some(written) = boolean(value).map(|value| if value { "1" } else { "" }) {
        return Ok(vec![written.to_owned()]);
    }
    if !is_list(value) {
        return one_namespace(value).map(|namespace| vec![namespace]);
    }
    entries(value)?
        .iter()
        .map(|(_, item)| one_namespace(item))
        .collect()
}

fn one_namespace(value: &Value<'_>) -> Result<String> {
    text(value)
        .map(str::to_owned)
        .or_else(|| integer(value))
        .ok_or_else(|| Error::InvalidArgument("every namespace is a string".into()))
}

/// PHP's options array: `only` and `except` filter; any other key only counts as "options are
/// set", which keeps the page off the generated file.
fn restrictions_from_map(value: &Value<'_>) -> Result<Restrictions> {
    let mut restrictions = Restrictions::new();
    for (name, item) in entries(value)? {
        match text(&name) {
            Some("only") if restrictions.only_namespaces().is_none() => {
                restrictions = restrictions.only(namespaces(&item)?);
            }
            Some("except") if restrictions.except_namespaces().is_none() => {
                restrictions = restrictions.except(namespaces(&item)?);
            }
            Some("only" | "except") => {
                return Err(Error::InvalidArgument(
                    "the options name `only` or `except` twice".into(),
                ));
            }
            _ => restrictions = restrictions.then_other(),
        }
    }
    Ok(restrictions)
}

fn entries<'a>(value: &Value<'a>) -> Result<Vec<(Value<'a>, Value<'a>)>> {
    value
        .entries(MAX_ARGUMENTS)
        .map_err(|_| Error::InvalidArgument("the argument is too large".into()))
}

/// PHP's `(string) $int`.
fn integer(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Int(int) => Some(int.to_string()),
        Value::Json(serde_json::Value::Number(number)) => number.as_i64().map(|int| int.to_string()),
        _ => None,
    }
}

fn boolean(value: &Value<'_>) -> Option<bool> {
    match value {
        Value::Bool(value) | Value::Json(serde_json::Value::Bool(value)) => Some(*value),
        _ => None,
    }
}

fn is_null(value: &Value<'_>) -> bool {
    matches!(value, Value::Null | Value::Json(serde_json::Value::Null))
}

/// A string, also when the view data is borrowed JSON.
fn text<'r, 'a>(value: &'r Value<'a>) -> Option<&'r str> {
    match value {
        Value::Str(text) | Value::Html(text) => Some(text),
        value => value.as_str(),
    }
}

fn is_list(value: &Value<'_>) -> bool {
    matches!(value, Value::List(_) | Value::Json(serde_json::Value::Array(_)))
}

fn is_map(value: &Value<'_>) -> bool {
    matches!(value, Value::Map(_) | Value::Json(serde_json::Value::Object(_)))
}

/// oxblade's expansion limit for one call's arguments.
const MAX_ARGUMENTS: usize = 256;

#[cfg(test)]
mod tests {
    use super::*;

    /// A value borrowed from JSON, as view data gives it.
    fn json(text: &str) -> Value<'static> {
        Value::Json(Box::leak(Box::new(
            serde_json::from_str(text).expect("valid JSON"),
        )))
    }

    fn call(values: &[Value<'_>], labels: &[Option<&str>]) -> Result<(Locales, Restrictions)> {
        arguments(values, labels).map(|parsed| (parsed.locales, parsed.restrictions))
    }

    fn namespaces(list: Option<&[String]>) -> Option<Vec<String>> {
        list.map(<[String]>::to_vec)
    }

    #[test]
    fn locales_in_every_form() {
        let labels = [None];
        let none = Restrictions::new();
        assert_eq!(
            call(&[Value::Null], &labels).expect("parsed"),
            (Locales::All, none.clone())
        );
        assert_eq!(
            call(&[Value::string("en, fr")], &labels).expect("parsed"),
            (Locales::List(vec!["en".into(), "fr".into()]), none.clone())
        );
        let list = Value::List(vec![Value::string("en"), Value::Int(123)]);
        assert_eq!(
            call(&[list], &labels).expect("parsed"),
            (Locales::List(vec!["en".into(), "123".into()]), none)
        );
        assert_eq!(
            call(&[json(r#"["fr"]"#)], &labels).expect("parsed"),
            (Locales::List(vec!["fr".into()]), Restrictions::new())
        );
        assert_eq!(call(&[json("null")], &labels).expect("parsed").0, Locales::All);
    }

    #[test]
    fn restrictions_from_maps_and_named_arguments() {
        let none = [None, None];
        let parsed = call(&[Value::string("en"), json(r#"{"only":["auth"]}"#)], &none).expect("parsed");
        assert_eq!(parsed.0, Locales::from("en"));
        assert_eq!(namespaces(parsed.1.only_namespaces()), Some(vec!["auth".into()]));
        let parsed = call(
            &[
                Value::string("en"),
                json(r#"{"only":null,"except":"admin","limit":10}"#),
            ],
            &none,
        )
        .expect("parsed");
        assert_eq!(namespaces(parsed.1.only_namespaces()), Some(Vec::new()));
        assert_eq!(
            namespaces(parsed.1.except_namespaces()),
            Some(vec!["admin".into()])
        );
        assert_eq!(
            parsed.1,
            Restrictions::new()
                .only(Vec::<String>::new())
                .except(["admin"])
                .then_other()
        );
        let named = [None, Some("only"), Some("except")];
        let parsed = call(
            &[Value::string("en"), json(r#"["auth"]"#), json(r#"["admin"]"#)],
            &named,
        )
        .expect("parsed");
        assert_eq!(
            namespaces(parsed.1.except_namespaces()),
            Some(vec!["admin".into()])
        );
        let false_only = call(&[Value::string("en"), json(r#"{"only":false}"#)], &none).expect("parsed");
        assert_eq!(
            namespaces(false_only.1.only_namespaces()),
            Some(vec![String::new()])
        );
        let int_only = call(&[Value::string("en"), json(r#"{"only":5}"#)], &none).expect("parsed");
        assert_eq!(namespaces(int_only.1.only_namespaces()), Some(vec!["5".into()]));
    }

    #[test]
    fn what_php_rejects_is_an_invalid_argument() {
        let one: &[Option<&str>] = &[None];
        let two: &[Option<&str>] = &[None, None];
        let three: &[Option<&str>] = &[None, None, None];
        for (values, labels) in [
            (vec![Value::Int(5)], one),
            (vec![json(r#"{"only":[]}"#)], one),
            (vec![Value::string("en"), Value::Null], two),
            (vec![Value::string("en"), Value::string("fr")], two),
            (vec![Value::string("en"), json("null")], two),
            (vec![json(r#"["en", 5.5]"#)], one),
            (vec![Value::Float(1.5)], one),
            (vec![Value::string("en"), json("{}"), Value::Null], three),
        ] {
            assert!(
                matches!(call(&values, labels), Err(Error::InvalidArgument(_))),
                "{values:?}"
            );
        }
        let named = [None, Some("limit")];
        assert!(matches!(
            call(&[Value::string("en"), Value::Int(1)], &named),
            Err(Error::InvalidArgument(_))
        ));
        let twice = [None, Some("only"), Some("only")];
        assert!(matches!(
            call(&[Value::string("en"), json("[]"), json("[]")], &twice),
            Err(Error::InvalidArgument(_))
        ));
        let unknown = [Some("locales")];
        assert!(matches!(
            call(&[json(r#"["en"]"#)], &unknown),
            Err(Error::InvalidArgument(_))
        ));
    }
}
