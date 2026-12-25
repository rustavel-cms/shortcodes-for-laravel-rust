#![cfg(feature = "minijinja")]

use laravel::container::Inject;
use laravel::foundation::ApplicationBuilder;
use laravel::prelude::{data, view};
use laravel::testing::prelude::*;
use shortcodes::{RegistersShortcodes, Shortcodes, ShortcodesServiceProvider};

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(ShortcodesServiceProvider);
        })
        .with_services(|app| {
            app.shortcodes().add("year", |_| "<time>2026</time>".to_string());
        })
        .with_views(|views, _| {
            views.namespace("fixtures", "tests/views");
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/page", async || {
                    view(
                        "fixtures::page",
                        data! { trusted => "<p>Since [year]</p>", typed => "<b> [year]" },
                    )
                });
                route.get("/names", async |shortcodes: Inject<Shortcodes>| {
                    shortcodes.names().join(",")
                });
            });
        })
}

fn create() -> Application {
    configure().create()
}

#[laravel::test(app = create)]
async fn the_filter_renders_in_a_template(app: Application) {
    let page = app.get("/page").await;

    page.assert_ok();
    assert_eq!(
        page.text().trim(),
        "<main><p>Since <time>2026</time></p></main><footer>&lt;b&gt; <time>2026</time></footer>"
    );
}

#[laravel::test(app = create)]
async fn the_list_can_be_injected(app: Application) {
    assert_eq!(app.get("/names").await.text(), "year");
}
