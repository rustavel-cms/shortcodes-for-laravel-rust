use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::Shortcodes;

/// Adds the `shortcodes` template filter and the [`Shortcodes`] service.
pub struct ShortcodesServiceProvider;

impl ServiceProvider for ShortcodesServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let shortcodes = app.shortcodes().clone();

        #[cfg(feature = "minijinja")]
        app.views().minijinja(move |environment| {
            use laravel::view::minijinja::Value;

            let shortcodes = shortcodes.clone();
            environment.add_filter("shortcodes", move |content: Value| {
                // Text nobody marked as trusted is escaped, as it is in any template.
                let html = match content.as_str() {
                    Some(html) if content.is_safe() => shortcodes.render_html(html),
                    Some(text) => shortcodes.render_text(text),
                    None => String::new(),
                };
                Value::from_safe_string(html)
            });
        });

        #[cfg(not(feature = "minijinja"))]
        drop(shortcodes);
    }
}

/// Gives providers and `with_services` the method `app.shortcodes()`.
pub trait RegistersShortcodes {
    /// The shortcodes of the application.
    fn shortcodes(&mut self) -> &mut Shortcodes;
}

impl RegistersShortcodes for Registrar {
    fn shortcodes(&mut self) -> &mut Shortcodes {
        self.builder()
    }
}
