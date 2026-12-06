#![no_main]

//! Every JSON file becomes JSON that parses again, encodes to itself, and holds no markup opener.
use libfuzzer_sys::fuzz_target;
use oxblade_matice_fuzz::{has_markup_opener, json_of};

fuzz_target!(|data: &[u8]| {
    if serde_json::from_slice::<serde_json::Value>(data).is_err() {
        return;
    }
    let Some(json) = json_of("x.json", data) else {
        return;
    };
    serde_json::from_str::<serde_json::Value>(&json).expect("the output is JSON");
    assert!(!has_markup_opener(&json), "{json}");
    // The rules are a fixpoint: encoding the output again gives the same bytes.
    assert_eq!(json_of("x.json", json.as_bytes()).as_deref(), Some(json.as_str()));
});
