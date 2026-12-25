//! Finds shortcodes in content. Everything it does not recognise stays text.

use std::collections::HashMap;

/// A part of the content, in the order it was written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    Text(&'a str),
    Tag {
        /// The whole shortcode as written, closing tag included.
        source: &'a str,
        name: &'a str,
        attributes: &'a str,
        inner: Option<&'a str>,
    },
}

/// Elements whose text is shown or run as written, so nothing in them is a shortcode.
const VERBATIM: [&str; 5] = ["pre", "code", "script", "style", "textarea"];

/// A longer tag stays text, so broken content cannot make the search slow.
const MAX_TAG: usize = 4096;

struct Tag<'a> {
    name: &'a str,
    attributes: &'a str,
    closes_itself: bool,
    end: usize,
}

/// What the first pass finds.
enum Token<'a> {
    /// The index of the closing token is filled in when it is found.
    Opening { at: usize, tag: Tag<'a>, closing: Option<usize> },
    Closing { at: usize, end: usize },
    Escaped { at: usize, end: usize },
}

pub(crate) fn is_name(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphabetic())
        && name.bytes().all(is_name_byte)
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

/// Splits content into text and the shortcodes `known` accepts. With `html`,
/// tags inside [`VERBATIM`] elements and inside HTML tags are left alone.
pub(crate) fn pieces<'a>(
    content: &'a str,
    html: bool,
    known: impl Fn(&str) -> bool,
) -> Vec<Piece<'a>> {
    let tokens = tokens(content, html, known);
    let mut pieces = Vec::new();
    let mut text_from = 0;
    let mut index = 0;

    while let Some(token) = tokens.get(index) {
        index += 1;
        match token {
            // A closing tag without its opening tag.
            Token::Closing { .. } => {}
            Token::Escaped { at, end } => {
                push_text(&mut pieces, &content[text_from..*at]);
                push_text(&mut pieces, &content[at + 1..end - 1]);
                text_from = *end;
            }
            Token::Opening { at, tag, closing } => {
                push_text(&mut pieces, &content[text_from..*at]);
                let pair = closing.and_then(|closing| match tokens[closing] {
                    Token::Closing { at, end } => Some((closing, at, end)),
                    _ => None,
                });
                let (inner, end) = match pair {
                    Some((closing, from, to)) => {
                        index = closing + 1;
                        (Some(&content[tag.end..from]), to)
                    }
                    None => (None, tag.end),
                };
                pieces.push(Piece::Tag {
                    source: &content[*at..end],
                    name: tag.name,
                    attributes: tag.attributes,
                    inner,
                });
                text_from = end;
            }
        }
    }
    push_text(&mut pieces, &content[text_from..]);
    pieces
}

/// Finds every tag in one pass and pairs each closing tag with the last tag
/// of the same name that is still open.
fn tokens<'a>(content: &'a str, html: bool, known: impl Fn(&str) -> bool) -> Vec<Token<'a>> {
    let bytes = content.as_bytes();
    let mut tokens = Vec::new();
    let mut open: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut at = 0;

    while at < bytes.len() {
        if html && bytes[at] == b'<' {
            at = skip_html(content, at);
            continue;
        }
        if bytes[at] != b'[' {
            at += 1;
            continue;
        }
        // `[[name]]` is how an editor writes a shortcode without running it.
        if bytes.get(at + 1) == Some(&b'[')
            && let Some(tag) = opening(content, at + 1).filter(|tag| known(tag.name))
            && bytes.get(tag.end) == Some(&b']')
        {
            tokens.push(Token::Escaped { at, end: tag.end + 1 });
            at = tag.end + 1;
        } else if let Some((name, end)) = closing(content, at) {
            if let Some(opened) = open.get_mut(name).and_then(Vec::pop) {
                let index = tokens.len();
                if let Token::Opening { closing, .. } = &mut tokens[opened] {
                    *closing = Some(index);
                }
                tokens.push(Token::Closing { at, end });
            }
            at = end;
        } else if let Some(tag) = opening(content, at).filter(|tag| known(tag.name)) {
            let end = tag.end;
            if !tag.closes_itself {
                open.entry(tag.name).or_default().push(tokens.len());
            }
            tokens.push(Token::Opening { at, tag, closing: None });
            at = end;
        } else {
            at += 1;
        }
    }
    tokens
}

fn push_text<'a>(pieces: &mut Vec<Piece<'a>>, text: &'a str) {
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
}

/// Reads `[name attributes]` or `[name attributes /]` at `at`.
fn opening(content: &str, at: usize) -> Option<Tag<'_>> {
    let bytes = content.as_bytes();
    let name_from = at + 1;
    let mut end = name_from;
    while bytes.get(end).copied().is_some_and(is_name_byte) {
        end += 1;
    }
    let name = &content[name_from..end];
    // Rich text editors write some of the spaces as non-breaking ones.
    let after = &content[end..];
    let name_ends = after.starts_with(|next: char| next.is_whitespace() || matches!(next, ']' | '/'))
        || after.starts_with("&nbsp;");
    if !is_name(name) || !name_ends {
        return None;
    }

    // A `]` inside a quoted value does not end the tag.
    let attributes_from = end;
    let mut quote = None;
    loop {
        let byte = *bytes.get(end)?;
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b']' => break,
            None if byte == b'[' => return None,
            None => {}
        }
        end += 1;
        if end - at > MAX_TAG {
            return None;
        }
    }
    let attributes = content[attributes_from..end].trim();
    let closes_itself = attributes.ends_with('/');
    Some(Tag {
        name,
        attributes: attributes.strip_suffix('/').unwrap_or(attributes).trim_end(),
        closes_itself,
        end: end + 1,
    })
}

/// Reads `[/name]` at `at`.
fn closing(content: &str, at: usize) -> Option<(&str, usize)> {
    let rest = content[at..].strip_prefix("[/")?;
    let length = rest.bytes().take_while(|byte| is_name_byte(*byte)).count();
    let name = &rest[..length];
    (is_name(name) && rest[length..].starts_with(']')).then_some((name, at + length + 3))
}

/// The end of the HTML tag, comment or verbatim element that starts at `at`.
fn skip_html(content: &str, at: usize) -> usize {
    let rest = &content[at..];
    if rest.starts_with("<!--") {
        return rest.find("-->").map_or(content.len(), |end| at + end + 3);
    }
    if !rest[1..].starts_with(|next: char| next.is_ascii_alphabetic() || next == '/') {
        return at + 1;
    }

    let bytes = rest.as_bytes();
    let mut quote = None;
    let mut end = 1;
    while let Some(&byte) = bytes.get(end) {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => break,
            // Not a tag after all.
            None if byte == b'<' => return at + 1,
            None => {}
        }
        end += 1;
    }
    if end >= bytes.len() {
        return at + 1;
    }
    let after = at + end + 1;

    for element in VERBATIM {
        let is_element = rest
            .get(1..=element.len())
            .is_some_and(|name| name.eq_ignore_ascii_case(element))
            && !bytes[element.len() + 1].is_ascii_alphanumeric()
            && bytes[element.len() + 1] != b'-';
        if is_element {
            let close = format!("</{element}");
            return bytes[end + 1..]
                .windows(close.len())
                .position(|window| window.eq_ignore_ascii_case(close.as_bytes()))
                .map_or(content.len(), |found| after + found);
        }
    }
    after
}

/// Reads `name="value" name='value' name=value name`. With `html`, the
/// entities an HTML editor writes for quotes and signs are decoded.
pub(crate) fn attributes(source: &str, html: bool) -> Vec<(String, String)> {
    let decoded;
    let source = if html {
        decoded = decode(source);
        decoded.as_str()
    } else {
        source
    };

    let mut attributes = Vec::new();
    let mut rest = source.trim_start();
    while !rest.is_empty() {
        let name_end = rest
            .find(|character: char| character.is_whitespace() || character == '=')
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        rest = rest[name_end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            (value, rest) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let body = &after[1..];
                    match body.find(quote) {
                        Some(end) => (&body[..end], &body[end + 1..]),
                        None => (body, ""),
                    }
                }
                _ => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
            };
        }
        if !name.is_empty() {
            attributes.push((name.to_string(), value.to_string()));
        }
        rest = rest.trim_start();
    }
    attributes
}

fn decode(source: &str) -> String {
    source
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace('\u{a0}', " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
