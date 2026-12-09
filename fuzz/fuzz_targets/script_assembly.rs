#![no_main]

//! Arbitrary locales over arbitrary JSON: the script element cannot be closed or changed.
use libfuzzer_sys::fuzz_target;
use oxblade_matice::GenerateOptions;
use oxblade_matice_fuzz::{generator, has_markup_opener, script_body};

fuzz_target!(|data: &[u8]| {
    let Some(at) = data.iter().position(|byte| *byte == b'\n') else {
        return;
    };
    let Ok(locale) = std::str::from_utf8(&data[..at]) else {
        return;
    };
    let Some((_base, matice)) = generator("en/x.json", &data[at + 1..], locale) else {
        return;
    };
    let Ok(html) = matice.generate("", &GenerateOptions::new()) else {
        return;
    };
    let body = script_body(&html);
    assert!(!body.is_empty());
    assert!(!has_markup_opener(body), "{body}");
    // Neither a locale literal nor JSON holds a line break, so the start of the last line names
    // the object, whatever the text before it says.
    let json = body
        .rsplit_once("\n  translations: ")
        .and_then(|(_, json)| json.strip_suffix("\n}\n;\n"))
        .expect("the object");
    serde_json::from_str::<serde_json::Value>(json).expect("JSON");
    let literal_end = body.find(",\n  fallbackLocale: ").expect("the locale literal");
    assert!(body.starts_with("; const Matice = {\n  locale: '"));
    assert!(body[..literal_end].ends_with('\''));
});
