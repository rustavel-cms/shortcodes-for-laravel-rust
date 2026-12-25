use shortcodes::{Shortcodes, escape};

fn shortcodes() -> Shortcodes {
    let shortcodes = Shortcodes::default();
    shortcodes
        .add("gallery", |tag| {
            format!(
                "<div data-id=\"{}\">{}</div>",
                escape(tag.get_or("id", "none")),
                escape(tag.get_or("title", ""))
            )
        })
        .add("note", |tag| format!("<aside>{}</aside>", tag.content().unwrap_or("empty")))
        .add("count", |tag| tag.parse::<u32>("n").map_or("?".into(), |n| (n + 1).to_string()))
        .add("wide", |tag| tag.has("full").to_string());
    shortcodes
}

#[track_caller]
fn html(content: &str, expected: &str) {
    assert_eq!(shortcodes().render_html(content), expected);
}

#[test]
fn a_tag_is_replaced_and_the_rest_is_kept() {
    html("<p>a [gallery id=\"3\"] b</p>", "<p>a <div data-id=\"3\"></div> b</p>");
    html("[gallery id='3' /]é[gallery id=4]", "<div data-id=\"3\"></div>é<div data-id=\"4\"></div>");
    html("[count n=41] [count n=x] [wide full] [wide]", "42 ? true false");
}

#[test]
fn a_pair_gives_its_content_to_the_handler() {
    html("[note]a [count n=1] b[/note]", "<aside>a 2 b</aside>");
    html("[note]a[note]b[/note]c[/note]d", "<aside>a<aside>b</aside>c</aside>d");
    html("[note] open", "<aside>empty</aside> open");
    html("[note /]x[/note]", "<aside>empty</aside>x[/note]");
}

#[test]
fn what_is_not_a_registered_shortcode_stays_text() {
    for content in [
        "[unknown id=\"1\"]", "[1]", "[ gallery]", "[gallery", "[gallery id=\"]", "[/note]",
        "a[0] = b[1]", "[gallerys]", "[", "]", "[]", "[[", "",
        "[galerie-é]",
    ] {
        html(content, content);
    }
}

#[test]
fn double_brackets_show_the_tag_as_written() {
    html("[[gallery id=\"3\"]]", "[gallery id=\"3\"]");
    html("[[unknown]]", "[[unknown]]");
}

#[test]
fn code_attributes_and_comments_are_left_alone() {
    for content in [
        "<pre>[gallery]</pre>",
        "<CODE class=\"x\">[gallery]</CODE>",
        "<script>a = [gallery]</script>",
        "<a title=\"[gallery]\" href='[count n=1]'>x</a>",
        "<!-- [gallery] -->",
        "<pre>[gallery]",
    ] {
        html(content, content);
    }
    html("<code>[count n=1]</code>[count n=1]", "<code>[count n=1]</code>2");
    html("<codec>[count n=1]</codec> 1 < 2 [count n=1]", "<codec>2</codec> 1 < 2 2");
    html("[note]<code>[/note]</code>x[/note]", "<aside><code>[/note]</code>x</aside>");
}

#[test]
fn entities_of_a_rich_text_editor_are_understood() {
    html(
        "[gallery&nbsp;id=&quot;3&quot; title=&quot;Tom &amp; Ann&quot;]",
        "<div data-id=\"3\">Tom &amp; Ann</div>",
    );
    html("[gallery\u{a0}id=\"3\"]", "<div data-id=\"3\"></div>");
    html("[gallery title=\"a ] b\"]", "<div data-id=\"none\">a ] b</div>");
}

#[test]
fn plain_text_is_escaped_around_the_shortcodes() {
    let shortcodes = shortcodes();
    assert_eq!(
        shortcodes.render_text("<script>x</script> [count n=1] [note]<b>[/note]"),
        "&lt;script&gt;x&lt;/script&gt; 2 <aside>&lt;b&gt;</aside>"
    );
}

#[test]
fn an_excerpt_has_no_shortcodes() {
    assert_eq!(shortcodes().strip("a [gallery id=\"3\"]b [note]c [count][/note] [x]"), "a b c  [x]");
}

#[test]
fn nesting_has_a_limit() {
    let depth = 40;
    let content = format!("{}x{}", "[note]".repeat(depth), "[/note]".repeat(depth));
    let output = shortcodes().render_html(&content);
    assert_eq!(output.matches("<aside>").count(), 8);
    assert!(output.contains("[note]"));
}

#[test]
fn a_handler_may_use_the_same_list() {
    let shortcodes = shortcodes();
    let inside = shortcodes.clone();
    shortcodes.add("twice", move |_| inside.render_html("[count n=1][count n=1]"));
    assert_eq!(shortcodes.render_html("[twice]"), "22");
    assert_eq!(shortcodes.names(), ["count", "gallery", "note", "twice", "wide"]);
}

#[test]
#[should_panic(expected = "is not a shortcode name")]
fn a_name_that_could_never_match_is_refused() {
    shortcodes().add("my gallery", |_| String::new());
}

#[test]
fn crossed_pairs_keep_their_text() {
    let shortcodes = shortcodes();
    shortcodes.add("box", |tag| format!("({})", tag.content().unwrap_or("-")));
    assert_eq!(
        shortcodes.render_html("[note]a[box]b[/note]c[/box]"),
        "<aside>a(-)b</aside>c[/box]"
    );
    assert_eq!(shortcodes.render_html("[note][note]x[/note]"), "<aside>empty</aside><aside>x</aside>");
}

#[test]
fn broken_content_does_not_take_long() {
    let shortcodes = shortcodes();
    let started = std::time::Instant::now();
    for piece in ["[note]", "[note ", "[note \"", "[note a='", "[[note]", "<a", "<a \"", "<pre>", "<!--", "[/note]"] {
        let content = piece.repeat(300_000 / piece.len());
        shortcodes.render_html(&content);
        shortcodes.render_html(&format!("{content}[/note]"));
        shortcodes.render_text(&content);
        shortcodes.strip(&content);
    }
    let took = started.elapsed();
    assert!(took.as_secs() < 20, "took {took:?}");
}
