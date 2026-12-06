//! The Laravel for Rust integration: the service provider and `matice:generate`.
//!
//! PHP: `MaticeServiceProvider` and `TranslationsGeneratorCommand`, which Composer discovers. A
//! Laravel for Rust application adds [`MaticeServiceProvider`] to its providers itself, next to
//! `oxblade_laravel::BladeServiceProvider`.

use std::sync::{Arc, OnceLock};

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use oxblade_laravel::translation::TranslationConfig;
use oxblade_laravel::try_register_blade_extensions;

use crate::{Matice, MaticeConfig, blade};

mod command;

pub use command::TranslationsGeneratorCommand;

/// Binds `Matice` in the container, registers `@translations` and `matice:generate`, and sets the
/// defaults of [`MaticeConfig`] when the application has none. PHP: `MaticeServiceProvider`.
///
/// The application sets its settings in `with_config`, after this provider's defaults:
/// `config.section_mut::<MaticeConfig>()`. The locale and the fallback locale come from
/// [`TranslationConfig`] when the application sets it (`APP_LOCALE`, `APP_FALLBACK_LOCALE`), and
/// from `en` otherwise, PHP's defaults.
#[derive(Clone, Debug, Default)]
pub struct MaticeServiceProvider {
    matice: Arc<OnceLock<Arc<Matice>>>,
}

impl MaticeServiceProvider {
    /// A provider with no settings of its own.
    pub fn new() -> Self {
        Self::default()
    }
}

impl ServiceProvider for MaticeServiceProvider {
    fn config(&self, config: &mut Config, _env: &Env) {
        if config.get::<MaticeConfig>().is_none() {
            let base_path = config.app.base_path.clone();
            config.set(MaticeConfig::new(&base_path));
        }
        let shared = Arc::clone(&self.matice);
        try_register_blade_extensions(config, move |builder, config| {
            blade::register(builder, shared_or_built(&shared, config))
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.instance_as(shared_or_built(&self.matice, app.config()));
        app.commands().add::<TranslationsGeneratorCommand>();
    }
}

/// The one `Matice` of the application: built the first time it is needed from the final
/// configuration, then shared by the directive, the command and the container.
fn shared_or_built(shared: &OnceLock<Arc<Matice>>, config: &Config) -> Arc<Matice> {
    Arc::clone(shared.get_or_init(|| Arc::new(matice_of(config))))
}

fn matice_of(config: &Config) -> Matice {
    let settings = config
        .get::<MaticeConfig>()
        .cloned()
        .unwrap_or_else(|| MaticeConfig::new(&config.app.base_path));
    let locale = config.get::<TranslationConfig>().cloned().unwrap_or_default();
    Matice::new(settings)
        .with_locale(locale.locale)
        .with_fallback_locale(locale.fallback_locale)
}
