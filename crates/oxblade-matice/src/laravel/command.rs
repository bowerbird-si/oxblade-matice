//! `matice:generate`. PHP: `TranslationsGeneratorCommand`.

use laravel::console::{Console, clap};
use laravel::container::Inject;

use crate::Matice;

/// Generate the JavaScript file for a build process. PHP: `matice:generate`.
#[derive(clap::Parser)]
#[command(name = "matice:generate")]
pub struct TranslationsGeneratorCommand {
    /// Omit the export statement.
    #[arg(long)]
    no_export: bool,
}

#[laravel::console::command]
impl TranslationsGeneratorCommand {
    /// PHP prints the same line.
    async fn handle(self, matice: Inject<Matice>, console: &mut Console) -> laravel::Result<()> {
        let path = matice
            .generate_file(!self.no_export)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        console.info(format!(
            "Matice translations file generated at {}",
            path.display()
        ));
        Ok(())
    }
}
