#![no_main]

//! Arbitrary namespaces and locales on a fixed tree: never a panic, always JSON.
use libfuzzer_sys::fuzz_target;
use oxblade_matice::{Matice, MaticeConfig};
use oxblade_matice_fuzz::call;

const TREE: &[(&str, &str)] = &[
    ("lang/en.json", r#"{"welcome":"Hello","0":"zero","a.b":"dotted"}"#),
    ("lang/en/auth.json", r#"{"failed":"Nope","list":[1,2]}"#),
    ("lang/en/admin/users.json", r#"{"title":"Users"}"#),
    ("lang/fr/auth.json", r#"{"failed":"Non"}"#),
    ("lang/123.json", r#"{"num":"numeric"}"#),
];

fuzz_target!(|data: &[u8]| {
    let Some((locales, restrictions)) = call(data) else {
        return;
    };
    let Ok(base) = tempfile::tempdir() else {
        return;
    };
    for (file, text) in TREE {
        let path = base.path().join(file);
        if std::fs::create_dir_all(path.parent().expect("a parent")).is_err()
            || std::fs::write(path, text).is_err()
        {
            return;
        }
    }
    let matice = Matice::new(MaticeConfig::new(base.path()));
    let Ok(translations) = matice.translations(locales, &restrictions) else {
        return;
    };
    let json = translations.to_json();
    let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    assert!(!oxblade_matice_fuzz::has_proto_key(&value));
});
