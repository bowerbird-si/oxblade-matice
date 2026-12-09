#![no_main]

//! Arbitrary argument lists for `@translations`: a page or an error, never a panic, and never a
//! script element that holds more than this crate wrote.
use std::sync::Arc;

use libfuzzer_sys::fuzz_target;
use oxblade::engine::Environment;
use oxblade::loader::MemoryLoader;
use oxblade_matice::{Matice, MaticeConfig, blade};
use oxblade_matice_fuzz::{has_markup_opener, script_body};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(base) = tempfile::tempdir() else {
        return;
    };
    // A real tree, so that valid arguments reach a successful serialization.
    let en = base.path().join("lang/en");
    if std::fs::create_dir_all(&en)
        .and_then(|()| std::fs::write(en.join("auth.json"), r#"{"failed":"no"}"#))
        .is_err()
    {
        return;
    }
    let matice = Arc::new(Matice::new(MaticeConfig::new(base.path())).with_locale(text));
    let Ok(environment) = blade::register(
        Environment::builder(MemoryLoader::new().view("probe", format!("@translations({text})"))),
        matice,
    ) else {
        return;
    };
    let environment = environment.build();
    if let Ok(html) = environment.render("probe", Default::default()) {
        assert_eq!(html.matches("<script id=\"matice-translations\">").count(), 1);
        assert!(!has_markup_opener(script_body(&html)), "{html}");
    }
});
