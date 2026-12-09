#![no_main]

//! Arbitrary bytes at the generated file's path: used only when they parse, written again, never
//! inlined.
use libfuzzer_sys::fuzz_target;
use oxblade_matice::GenerateOptions;
use oxblade_matice_fuzz::{generator, has_markup_opener, script_body};

fuzz_target!(|data: &[u8]| {
    let Some((_base, matice)) = generator("en/x.json", br#"{"k":"v"}"#, "en") else {
        return;
    };
    let path = matice.config().generate_translations_path.clone();
    if std::fs::create_dir_all(path.parent().expect("a parent")).is_err()
        || std::fs::write(&path, data).is_err()
    {
        return;
    }
    let Ok(html) = matice.generate("", &GenerateOptions::new().use_cache(true)) else {
        return;
    };
    if html.contains("<!-- Using cached translations -->") {
        assert!(!has_markup_opener(script_body(&html)), "{html}");
        let body = script_body(&html);
        let json = body
            .rsplit_once("\n  translations: ")
            .and_then(|(_, json)| json.rsplit_once("\n}").map(|(json, _)| json))
            .expect("the object");
        serde_json::from_str::<serde_json::Value>(json).expect("the file was written again as JSON");
    }
});
