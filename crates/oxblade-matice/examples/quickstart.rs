//! Print the script element `@translations` writes for a small lang directory. The README shows
//! this program; CI builds and runs it.
use oxblade_matice::{GenerateOptions, Matice, MaticeConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = tempfile::tempdir()?;
    let lang = base.path().join("lang");
    std::fs::create_dir_all(lang.join("en"))?;
    std::fs::write(lang.join("en/greet.json"), r#"{"hello": "Hello :name!"}"#)?;
    std::fs::write(lang.join("fr.json"), r#"{"hello": "Bonjour :name!"}"#)?;

    let matice = Matice::new(MaticeConfig::new(base.path())).with_locale("fr");
    print!("{}", matice.generate("fr", &GenerateOptions::new())?);
    Ok(())
}
