# Shortcodes for Laravel for Rust

Let editors place galleries, forms and other blocks in their content. They write `[gallery id="3"]`; your Rust code decides what HTML takes its place.

```html
{{ page.body_html|safe|shortcodes }}
```

A community package for applications made with [Laravel for Rust](https://laravel.com/rust/docs). It is not affiliated with or endorsed by Laravel. Laravel is a trademark of Laravel Holdings, Inc.

## Install

```shell
cargo add shortcodes-for-laravel-rust
```

Register the provider and your shortcodes in `src/app.rs`:

```rust
use shortcodes::{RegistersShortcodes, ShortcodesServiceProvider, escape};

Application::configure()
    .with_providers(|providers| {
        providers.add(ShortcodesServiceProvider);
    })
    .with_services(|app| {
        app.shortcodes()
            .add("youtube", |tag| {
                format!(
                    r#"<iframe src="https://www.youtube-nocookie.com/embed/{}" title="{}"></iframe>"#,
                    escape(tag.get_or("id", "")),
                    escape(tag.get_or("title", "Video")),
                )
            })
            .add("note", |tag| {
                format!("<aside>{}</aside>", tag.content().unwrap_or(""))
            });
    })
```

A package registers its own shortcodes the same way, in the `register` method of its service provider.

## What an editor can write

| Written | Meaning |
|---|---|
| `[youtube id="abc" title="Demo"]` | A shortcode with attributes. Quotes may be `"`, `'` or left out. |
| `[youtube id="abc" /]` | The same, closed explicitly. |
| `[note]Any text, or [year][/note]` | A pair. The handler gets the content with its shortcodes already rendered. |
| `[[note]]` | Shows `[note]` as text. |

These stay exactly as written: names nobody registered, and anything inside `<pre>`, `<code>`, `<script>`, `<style>`, `<textarea>`, an HTML comment or an HTML tag. The `&quot;` and `&nbsp;` that rich text editors put in a shortcode are understood.

## In a handler

| Call | Result |
|---|---|
| `tag.get("id")` | The value as typed, or `None` |
| `tag.get_or("id", "1")` | The value, or a default when it is missing or empty |
| `tag.parse::<u32>("limit")` | The value read as a number or another type |
| `tag.has("wide")` | Whether the attribute is there, with or without a value |
| `tag.content()` | The HTML between the two tags of a pair |

Handlers are synchronous. Load what they need from the database before you render the page.

## Safety

- A handler returns trusted HTML. Attribute values are what the editor typed, so pass them through `escape`.
- `{{ text|shortcodes }}` without `safe` escapes everything around the shortcodes. Use that form for content from people you do not trust, and register only shortcodes they may use.
- Pairs can be nested eight levels deep, and a single tag can be 4 KB long. Reading time grows in line with the length of the content, broken tags included.

## Outside a template

```rust
let html = shortcodes.render_html(&page.body_html); // trusted HTML
let html = shortcodes.render_text(&comment.text);   // escapes the rest
let text = shortcodes.strip(&page.body_html);       // for an excerpt
```

Inject the list into a handler with `Inject<Shortcodes>`. Without the template filter, turn default features off.

## Versions

Works with `laravel-rust` 0.7 and Rust 1.99 or newer.

## License

[MIT](LICENSE). Made by the team behind [Rustavel CMS](https://rustavel.dev), a self-hosted content management system built on Laravel for Rust.
