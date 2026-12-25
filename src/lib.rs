//! Shortcodes for applications made with Laravel for Rust.
//!
//! An editor writes `[gallery id="3"]` in a page, and your code decides what
//! HTML takes its place. Register the shortcodes in a service provider or in
//! `with_services`, then pass the content through the `shortcodes` filter:
//!
//! ```html
//! {{ page.body_html|safe|shortcodes }}
//! ```
//!
//! The parser has no dependency on the framework and can be used alone:
//!
//! ```
//! use shortcodes::Shortcodes;
//!
//! let shortcodes = Shortcodes::default();
//! shortcodes.add("year", |_| "2026".to_string());
//!
//! assert_eq!(shortcodes.render_html("<p>Since [year]</p>"), "<p>Since 2026</p>");
//! ```

mod parser;
mod provider;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub use provider::{RegistersShortcodes, ShortcodesServiceProvider};

/// How deep shortcodes may be placed inside one another. Deeper ones stay text.
const MAX_DEPTH: usize = 8;

type Handler = Arc<dyn Fn(&Shortcode<'_>) -> String + Send + Sync>;

/// One shortcode found in the content, as its handler receives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcode<'a> {
    pub(crate) name: &'a str,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) content: Option<String>,
}

impl Shortcode<'_> {
    /// The name the shortcode was written with.
    pub fn name(&self) -> &str {
        self.name
    }

    /// The value of an attribute. An attribute without a value is an empty string.
    ///
    /// The value is what the editor typed and is not escaped: pass it through
    /// [`escape`] before you put it in HTML.
    pub fn get(&self, attribute: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(attribute))
            .map(|(_, value)| value.as_str())
    }

    /// The value of an attribute, or `default` when it is missing or empty.
    pub fn get_or<'b>(&'b self, attribute: &str, default: &'b str) -> &'b str {
        self.get(attribute)
            .filter(|value| !value.is_empty())
            .unwrap_or(default)
    }

    /// An attribute read as another type, such as a number.
    pub fn parse<T: std::str::FromStr>(&self, attribute: &str) -> Option<T> {
        self.get(attribute)?.trim().parse().ok()
    }

    /// Whether an attribute is present, with or without a value.
    pub fn has(&self, attribute: &str) -> bool {
        self.get(attribute).is_some()
    }

    /// The HTML between the opening and the closing tag, with the shortcodes
    /// inside it already rendered. `None` when there is no closing tag.
    pub fn content(&self) -> Option<&str> {
        self.content.as_deref()
    }
}

/// The shortcodes of an application. A clone shares the same list.
#[derive(Clone, Default)]
pub struct Shortcodes {
    handlers: Arc<RwLock<HashMap<String, Handler>>>,
}

impl Shortcodes {
    /// Registers a shortcode. The handler returns trusted HTML. Registering a
    /// name again replaces its handler.
    ///
    /// # Panics
    ///
    /// When the name holds anything but ASCII letters, digits, `-` and `_`, or
    /// does not start with a letter. Such a name could never be found.
    pub fn add(
        &self,
        name: impl Into<String>,
        handler: impl Fn(&Shortcode<'_>) -> String + Send + Sync + 'static,
    ) -> &Self {
        let name = name.into();
        assert!(
            parser::is_name(&name),
            "`{name}` is not a shortcode name: use ASCII letters, digits, `-` and `_`, starting with a letter"
        );
        self.handlers
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(name, Arc::new(handler));

        self
    }

    /// The registered names, in alphabetical order.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.read().keys().cloned().collect();
        names.sort();
        names
    }

    /// Renders the shortcodes of trusted HTML and leaves the rest as it is.
    pub fn render_html(&self, html: &str) -> String {
        self.render(html, false, 0)
    }

    /// Renders the shortcodes of plain text and escapes everything else.
    pub fn render_text(&self, text: &str) -> String {
        self.render(text, true, 0)
    }

    /// The content without its registered shortcodes, for an excerpt or a
    /// meta description. The text inside a closed pair is kept.
    pub fn strip(&self, content: &str) -> String {
        let handlers = self.read().clone();
        strip(content, &handlers, 0)
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, Handler>> {
        self.handlers
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn render(&self, content: &str, escaped: bool, depth: usize) -> String {
        // A copy of the list, so a handler may itself render shortcodes or register one.
        let handlers = self.read().clone();
        let mut output = String::with_capacity(content.len());
        for piece in parser::pieces(content, !escaped, |name| handlers.contains_key(name)) {
            match piece {
                parser::Piece::Text(text) if escaped => output.push_str(&escape(text)),
                parser::Piece::Text(text) => output.push_str(text),
                parser::Piece::Tag { source, .. } if depth >= MAX_DEPTH => {
                    output.push_str(&if escaped { escape(source) } else { source.into() });
                }
                parser::Piece::Tag { name, attributes, inner, .. } => {
                    let shortcode = Shortcode {
                        name,
                        attributes: parser::attributes(attributes, !escaped),
                        content: inner.map(|inner| self.render(inner, escaped, depth + 1)),
                    };
                    output.push_str(&handlers[name](&shortcode));
                }
            }
        }
        output
    }
}

impl std::fmt::Debug for Shortcodes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("Shortcodes").field(&self.names()).finish()
    }
}

fn strip(content: &str, handlers: &HashMap<String, Handler>, depth: usize) -> String {
    parser::pieces(content, true, |name| handlers.contains_key(name))
        .into_iter()
        .map(|piece| match piece {
            parser::Piece::Text(text) => text.to_string(),
            parser::Piece::Tag { inner: Some(inner), .. } if depth < MAX_DEPTH => {
                strip(inner, handlers, depth + 1)
            }
            parser::Piece::Tag { .. } => String::new(),
        })
        .collect()
}

/// Escapes text for use in HTML and in quoted attributes.
pub fn escape(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            other => output.push(other),
        }
    }
    output
}
