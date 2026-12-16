//! Safe server-side rendering of note Markdown.
//!
//! All raw HTML is escaped and displayed as text. Links are allowed only for
//! `http`, `https`, `mailto` and relative targets; other schemes are dropped.
//! Images are never rendered as `<img>`; their alt text is shown, linked only
//! when the image destination is safe.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Return true when a Markdown link/image destination is safe to emit.
///
/// Allowed: relative references and `http:`, `https:`, `mailto:` URLs. Anything
/// with another scheme (including `javascript:` and `data:`) is rejected,
/// regardless of ASCII case or leading control characters.
pub fn safe_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Neutralise control characters when checking the scheme, mirroring what
    // browsers do when parsing URLs (`java\tscript:` etc.).
    let normalized: String = trimmed
        .chars()
        .take_while(|ch| !ch.is_control())
        .collect::<String>()
        .trim_start()
        .to_string();
    if normalized.is_empty() {
        return None;
    }
    let lowered = normalized.to_ascii_lowercase();
    let colon = lowered.find(':');
    let boundary = lowered.find(['/', '?', '#']).unwrap_or(usize::MAX);
    if let Some(colon) = colon
        && colon < boundary
    {
        let scheme = &lowered[..colon];
        match scheme {
            "http" | "https" | "mailto" => {}
            _ => return None,
        }
    }
    if normalized.starts_with("//") || normalized.contains('\\') {
        return None;
    }
    Some(normalized)
}

fn heading_tag(level: HeadingLevel) -> (&'static str, &'static str) {
    match level {
        HeadingLevel::H1 => ("<h1>", "</h1>\n"),
        HeadingLevel::H2 => ("<h2>", "</h2>\n"),
        HeadingLevel::H3 => ("<h3>", "</h3>\n"),
        HeadingLevel::H4 => ("<h4>", "</h4>\n"),
        HeadingLevel::H5 => ("<h5>", "</h5>\n"),
        HeadingLevel::H6 => ("<h6>", "</h6>\n"),
    }
}

struct ImageState {
    dest: String,
    alt: String,
}

fn link_html(dest: &str, label: &str) -> String {
    match safe_url(dest) {
        Some(url) => format!(
            "<a href=\"{}\" rel=\"noopener noreferrer\">{}</a>",
            escape_html(&url),
            label
        ),
        None => label.to_string(),
    }
}

pub fn render_markdown(markdown: &str) -> String {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(markdown, options);
    let mut out = String::new();
    let mut link_stack: Vec<bool> = Vec::new();
    let mut image_stack: Vec<ImageState> = Vec::new();

    fn emit(out: &mut String, images: &mut [ImageState], html: &str) {
        if let Some(image) = images.last_mut() {
            image.alt.push_str(html);
        } else {
            out.push_str(html);
        }
    }

    for event in parser {
        // Inside an image alt text we only keep text (already HTML-escaped).
        if let Event::Start(Tag::Image { dest_url, .. }) = &event {
            image_stack.push(ImageState {
                dest: dest_url.to_string(),
                alt: String::new(),
            });
            continue;
        }
        if matches!(event, Event::End(TagEnd::Image)) {
            if let Some(image) = image_stack.pop() {
                let rendered = link_html(&image.dest, &image.alt);
                if let Some(parent) = image_stack.last_mut() {
                    parent.alt.push_str(&rendered);
                } else {
                    out.push_str(&rendered);
                }
            }
            continue;
        }
        if !image_stack.is_empty() {
            match event {
                Event::Text(text) | Event::Code(text) => {
                    emit(&mut out, &mut image_stack, &escape_html(&text));
                }
                Event::SoftBreak | Event::HardBreak => {
                    emit(&mut out, &mut image_stack, " ");
                }
                _ => {}
            }
            continue;
        }

        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => out.push_str("<p>"),
                Tag::Heading { level, .. } => out.push_str(heading_tag(level).0),
                Tag::BlockQuote(_) => out.push_str("<blockquote>\n"),
                Tag::CodeBlock(kind) => {
                    out.push_str("<pre><code");
                    if let CodeBlockKind::Fenced(language) = kind {
                        let clean: String = language
                            .chars()
                            .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
                            .collect();
                        if !clean.is_empty() {
                            out.push_str(" class=\"language-");
                            out.push_str(&escape_html(&clean));
                            out.push('"');
                        }
                    }
                    out.push('>');
                }
                Tag::List(Some(start)) => {
                    if start == 1 {
                        out.push_str("<ol>\n");
                    } else {
                        out.push_str(&format!("<ol start=\"{start}\">\n"));
                    }
                }
                Tag::List(None) => out.push_str("<ul>\n"),
                Tag::Item => out.push_str("<li>"),
                Tag::Emphasis => out.push_str("<em>"),
                Tag::Strong => out.push_str("<strong>"),
                Tag::Strikethrough => out.push_str("<del>"),
                Tag::Link { dest_url, .. } => {
                    let url = safe_url(&dest_url);
                    link_stack.push(url.is_some());
                    if let Some(url) = url {
                        out.push_str(&format!(
                            "<a href=\"{}\" rel=\"noopener noreferrer\">",
                            escape_html(&url)
                        ));
                    }
                }
                // Raw HTML blocks/tags are ignored as markup; their contents come
                // through as Event::Html / Event::InlineHtml and are escaped.
                Tag::HtmlBlock
                | Tag::FootnoteDefinition(_)
                | Tag::DefinitionList
                | Tag::DefinitionListTitle
                | Tag::DefinitionListDefinition
                | Tag::Table(_)
                | Tag::TableHead
                | Tag::TableRow
                | Tag::TableCell
                | Tag::Superscript
                | Tag::Subscript
                | Tag::MetadataBlock(_) => {}
                Tag::Image { .. } => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Paragraph => out.push_str("</p>\n"),
                TagEnd::Heading(level) => out.push_str(heading_tag(level).1),
                TagEnd::BlockQuote(_) => out.push_str("</blockquote>\n"),
                TagEnd::CodeBlock => out.push_str("</code></pre>\n"),
                TagEnd::List(ordered) => {
                    out.push_str(if ordered { "</ol>\n" } else { "</ul>\n" });
                }
                TagEnd::Item => out.push_str("</li>\n"),
                TagEnd::Emphasis => out.push_str("</em>"),
                TagEnd::Strong => out.push_str("</strong>"),
                TagEnd::Strikethrough => out.push_str("</del>"),
                TagEnd::Link => {
                    if link_stack.pop().unwrap_or(false) {
                        out.push_str("</a>");
                    }
                }
                TagEnd::HtmlBlock
                | TagEnd::FootnoteDefinition
                | TagEnd::DefinitionList
                | TagEnd::DefinitionListTitle
                | TagEnd::DefinitionListDefinition
                | TagEnd::Table
                | TagEnd::TableHead
                | TagEnd::TableRow
                | TagEnd::TableCell
                | TagEnd::Superscript
                | TagEnd::Subscript
                | TagEnd::MetadataBlock(_)
                | TagEnd::Image => {}
            },
            Event::Text(text) => out.push_str(&escape_html(&text)),
            Event::Code(text) => {
                out.push_str("<code>");
                out.push_str(&escape_html(&text));
                out.push_str("</code>");
            }
            Event::Html(raw) | Event::InlineHtml(raw) => out.push_str(&escape_html(&raw)),
            Event::InlineMath(raw) | Event::DisplayMath(raw) => {
                out.push_str(&escape_html(&raw));
            }
            Event::FootnoteReference(label) => {
                out.push_str(&escape_html(&format!("[{label}]")));
            }
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push_str("<br />\n"),
            Event::Rule => out.push_str("<hr />\n"),
            Event::TaskListMarker(checked) => {
                out.push_str(if checked { "[x] " } else { "[ ] " });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_raw_html_and_blocks_bad_schemes() {
        let html = render_markdown(
            "<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n\
             [ok](https://example.test) [rel](/builds/1) [mail](mailto:a@b.test)\n\n\
             [bad](javascript:alert(1)) [data](data:text/html,x) [enc](JaVaScRiPt:alert(1))",
        );
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.to_ascii_lowercase().contains("javascript:"), "{html}");
        assert!(!html.to_ascii_lowercase().contains("data:text"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(html.contains("href=\"https://example.test\""), "{html}");
        assert!(html.contains("href=\"/builds/1\""), "{html}");
        assert!(html.contains("href=\"mailto:a@b.test\""), "{html}");
        assert!(html.contains("onerror=alert(1)"), "{html}");
    }

    #[test]
    fn images_render_alt_text_only() {
        let html = render_markdown("![alt text](https://example.test/a.png)");
        assert!(!html.contains("<img"), "{html}");
        assert!(
            html.contains("href=\"https://example.test/a.png\""),
            "{html}"
        );
        assert!(html.contains(">alt text</a>"), "{html}");
        let unsafe_img = render_markdown("![alt](javascript:alert(1))");
        assert!(!unsafe_img.contains("href"), "{unsafe_img}");
        assert!(unsafe_img.contains("alt"), "{unsafe_img}");
    }
}
