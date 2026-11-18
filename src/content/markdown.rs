//! Markdown → accessible HTML.
//!
//! * GitHub-flavoured extensions (tables, task lists, footnotes, strikethrough).
//! * Headings get stable ids + an entry in the table of contents. If the body uses `#` (h1) we
//!   shift every heading down one level so the page keeps a single `<h1>` (the post title).
//! * Fenced code blocks are highlighted server-side with syntect (no client JS, no layout shift)
//!   and wrapped with a language label + copy button.
//! * Tables are wrapped in a focusable, labelled scroll container (WCAG 2.1.1 / 1.4.10).
//! * Images are lazy-loaded; relative image paths resolve to `/media/…` (S3 `media/` prefix).
use std::{collections::HashMap, fmt::Write, sync::LazyLock};

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use syntect::{
    html::{ClassStyle, ClassedHTMLGenerator},
    parsing::SyntaxSet,
    util::LinesWithEndings,
};

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

#[derive(Debug, Clone, PartialEq)]
pub struct TocItem {
    pub level: u8,
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Rendered {
    pub html: String,
    pub toc: Vec<TocItem>,
    /// Plain text (for search, word count and llms-full.txt).
    pub text: String,
    /// The first `# heading` text, used as a title fallback.
    pub first_heading: Option<String>,
    /// First image URL in the body, used as og:image fallback.
    pub first_image: Option<String>,
    pub has_code: bool,
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// URL-safe-ish anchor id that keeps CJK characters (browsers handle them fine in fragments).
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.trim().chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
            dash = false;
        } else if (c.is_whitespace() || c == '-' || c == '_') && !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn is_relative_url(u: &str) -> bool {
    !(u.is_empty()
        || u.starts_with('/')
        || u.starts_with('#')
        || u.starts_with("data:")
        || u.contains("://")
        || u.starts_with("mailto:"))
}

/// `images/a.png`, `./a.png`, `../media/a.png` → `/media/images/a.png`, `/media/a.png`, `/media/a.png`
pub fn resolve_media_url(u: &str) -> String {
    if !is_relative_url(u) {
        return u.to_string();
    }
    let mut p = u;
    loop {
        if let Some(r) = p.strip_prefix("./") {
            p = r;
        } else if let Some(r) = p.strip_prefix("../") {
            p = r;
        } else {
            break;
        }
    }
    let p = p.strip_prefix("media/").unwrap_or(p);
    format!("/media/{p}")
}

fn level_num(l: HeadingLevel) -> u8 {
    l as u8
}

fn shifted(l: HeadingLevel, shift: u8) -> u8 {
    (level_num(l) + shift).min(6)
}

/// Returns (language token, optional file title) from a fenced code info string.
/// Supports ```` ```rust ````, ```` ```rust title="src/main.rs" ```` and ```` ```rust:src/main.rs ````.
fn parse_info(info: &str) -> (String, Option<String>) {
    let info = info.trim();
    let (head, rest) = info.split_once(char::is_whitespace).unwrap_or((info, ""));
    let (lang, mut title) = match head.split_once(':') {
        Some((l, t)) if !t.is_empty() => (l.to_string(), Some(t.to_string())),
        _ => (head.to_string(), None),
    };
    if let Some(idx) = rest.find("title=") {
        let v = rest[idx + 6..].trim();
        let v = if let Some(stripped) = v.strip_prefix('"') {
            stripped.split('"').next().unwrap_or("")
        } else {
            v.split_whitespace().next().unwrap_or("")
        };
        if !v.is_empty() {
            title = Some(v.to_string());
        }
    }
    (lang.trim_start_matches('{').trim_end_matches('}').to_ascii_lowercase(), title)
}

fn lang_alias(lang: &str) -> &str {
    match lang {
        "sh" | "shell" | "zsh" | "console" | "shellscript" => "bash",
        "js" | "mjs" | "cjs" => "js",
        "ts" | "mts" | "cts" => "ts",
        "yml" => "yaml",
        "rs" => "rust",
        "py" => "python",
        "golang" => "go",
        "dockerfile" | "docker" => "Dockerfile",
        "jsonc" | "json5" => "json",
        "htm" | "xhtml" => "html",
        "hcl" | "tf" | "terraform" => "terraform",
        "kt" => "kotlin",
        "c++" | "cc" | "hpp" => "cpp",
        "cs" | "csharp" => "c#",
        other => other,
    }
}

pub fn highlight_code(code: &str, info: &str) -> String {
    let (lang, title) = parse_info(info);
    let plain = matches!(lang.as_str(), "" | "text" | "txt" | "plain" | "plaintext" | "output");
    let syntax = if plain {
        None
    } else {
        SYNTAXES
            .find_syntax_by_token(lang_alias(&lang))
            .or_else(|| SYNTAXES.find_syntax_by_token(&lang))
    };
    let label = match syntax {
        Some(s) => match s.name.as_str() {
            "Bourne Again Shell (bash)" => "Shell".to_string(),
            "JavaScript (Babel)" => "JavaScript".to_string(),
            "TypeScriptReact" => "TSX".to_string(),
            "Plain Text" => "文字".to_string(),
            other => other.to_string(),
        },
        None if plain => "文字".to_string(),
        None => lang.clone(),
    };
    let body = match syntax {
        Some(syntax) => {
            let mut generator = ClassedHTMLGenerator::new_with_class_style(
                syntax,
                &SYNTAXES,
                ClassStyle::SpacedPrefixed { prefix: "hl-" },
            );
            let mut ok = true;
            for line in LinesWithEndings::from(code) {
                if generator.parse_html_for_line_which_includes_newline(line).is_err() {
                    ok = false;
                    break;
                }
            }
            if ok { generator.finalize() } else { escape_html(code) }
        }
        None => escape_html(code),
    };
    let label_e = escape_html(&label);
    let mut out = String::with_capacity(body.len() + 400);
    let _ = write!(out, "<figure class=\"code-block\" data-lang=\"{}\">", escape_html(&lang));
    out.push_str("<div class=\"code-head\">");
    let _ = write!(out, "<span class=\"code-lang\">{label_e}</span>");
    if let Some(t) = &title {
        let _ = write!(out, "<span class=\"code-title\">{}</span>", escape_html(t));
    }
    let _ = write!(
        out,
        "<button type=\"button\" class=\"copy-btn\" data-copy aria-label=\"複製 {label_e} 程式碼\">\
         <svg aria-hidden=\"true\" focusable=\"false\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\"><path fill=\"currentColor\" d=\"M5 1h8v2H5zM3 3h2v10H3zm2 10h8v2H5zm8-10h2v10h-2zM7 5h4v2H7zm0 4h4v2H7z\"/></svg>\
         <span class=\"copy-label\">複製</span></button>"
    );
    out.push_str("</div>");
    let name = match &title {
        Some(t) => format!("{label} 程式碼:{t}"),
        None => format!("{label} 程式碼"),
    };
    let _ = write!(
        out,
        "<pre tabindex=\"0\" role=\"group\" aria-label=\"{}\"><code class=\"hl\">{}</code></pre></figure>",
        escape_html(&name),
        body
    );
    out
}

fn count_cjk(s: &str) -> usize {
    s.chars()
        .filter(|c| matches!(*c as u32, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff))
        .count()
}

/// Rough reading time: ~400 CJK characters or ~220 latin words per minute.
pub fn reading_minutes(text: &str) -> u32 {
    let cjk = count_cjk(text) as f64;
    let words = text
        .split(|c: char| c.is_whitespace() || count_cjk(c.encode_utf8(&mut [0; 4])) == 1)
        .filter(|w| w.chars().any(|c| c.is_ascii_alphanumeric()))
        .count() as f64;
    ((cjk / 400.0 + words / 220.0).ceil() as u32).max(1)
}

pub fn word_count(text: &str) -> usize {
    let cjk = count_cjk(text);
    let words = text
        .split(|c: char| c.is_whitespace() || count_cjk(c.encode_utf8(&mut [0; 4])) == 1)
        .filter(|w| w.chars().any(|c| c.is_ascii_alphanumeric()))
        .count();
    cjk + words
}

pub fn render(md: &str) -> Rendered {
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_GFM;
    let events: Vec<Event> = Parser::new_ext(md, opts).collect();

    let min_level = events
        .iter()
        .filter_map(|e| match e {
            Event::Start(Tag::Heading { level, .. }) => Some(level_num(*level)),
            _ => None,
        })
        .min()
        .unwrap_or(2);
    let shift = if min_level == 1 { 1 } else { 0 };

    let mut r = Rendered::default();
    let mut out: Vec<Event> = Vec::with_capacity(events.len());
    let mut used_ids: HashMap<String, usize> = HashMap::new();
    let mut footnotes: HashMap<String, usize> = HashMap::new();
    let mut current_footnote: Option<String> = None;
    let mut iter = events.into_iter();

    while let Some(ev) = iter.next() {
        match ev {
            Event::Start(Tag::Heading { level, id, classes, .. }) => {
                let mut inner = Vec::new();
                let mut text = String::new();
                for e in iter.by_ref() {
                    match &e {
                        Event::End(TagEnd::Heading(_)) => break,
                        Event::Text(t) | Event::Code(t) => text.push_str(t),
                        _ => {}
                    }
                    inner.push(e);
                }
                if level == HeadingLevel::H1 && r.first_heading.is_none() {
                    r.first_heading = Some(text.trim().to_string());
                }
                let base = id.map(|s| s.to_string()).unwrap_or_else(|| slugify(&text));
                let base = if base.is_empty() { "section".to_string() } else { base };
                let n = used_ids.entry(base.clone()).or_insert(0);
                *n += 1;
                let hid = if *n == 1 { base } else { format!("{base}-{n}") };
                let lvl = shifted(level, shift);
                let class = if classes.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"{}\"", escape_html(&classes.join(" ")))
                };
                if (2..=3).contains(&lvl) {
                    r.toc.push(TocItem { level: lvl, id: hid.clone(), text: text.trim().to_string() });
                }
                r.text.push_str(&text);
                r.text.push('\n');
                out.push(Event::Html(format!("<h{lvl} id=\"{}\"{class}>", escape_html(&hid)).into()));
                out.extend(inner);
                out.push(Event::Html(
                    format!(
                        "<a class=\"heading-anchor\" href=\"#{}\" aria-hidden=\"true\" tabindex=\"-1\">#</a></h{lvl}>\n",
                        escape_html(&hid)
                    )
                    .into(),
                ));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let info = match kind {
                    CodeBlockKind::Fenced(i) => i.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();
                for e in iter.by_ref() {
                    match e {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(t) => code.push_str(&t),
                        _ => {}
                    }
                }
                r.has_code = true;
                r.text.push_str(&code);
                r.text.push('\n');
                out.push(Event::Html(highlight_code(&code, &info).into()));
            }
            Event::Start(Tag::Image { dest_url, title, .. }) => {
                let mut alt = String::new();
                for e in iter.by_ref() {
                    match e {
                        Event::End(TagEnd::Image) => break,
                        Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                        _ => {}
                    }
                }
                let src = resolve_media_url(&dest_url);
                if r.first_image.is_none() {
                    r.first_image = Some(src.clone());
                }
                let title_attr = if title.is_empty() {
                    String::new()
                } else {
                    format!(" title=\"{}\"", escape_html(&title))
                };
                out.push(Event::Html(
                    format!(
                        "<img src=\"{}\" alt=\"{}\"{title_attr} loading=\"lazy\" decoding=\"async\">",
                        escape_html(&src),
                        escape_html(&alt)
                    )
                    .into(),
                ));
            }
            Event::Start(Tag::Link { dest_url, title, .. })
                if dest_url.starts_with("http://") || dest_url.starts_with("https://") =>
            {
                let title_attr = if title.is_empty() {
                    String::new()
                } else {
                    format!(" title=\"{}\"", escape_html(&title))
                };
                out.push(Event::Html(
                    format!(
                        "<a href=\"{}\"{title_attr} rel=\"noopener noreferrer\" class=\"ext\">",
                        escape_html(&dest_url)
                    )
                    .into(),
                ));
            }
            // Footnotes: numbered in reference order, ids prefixed (`fn-…`) so they never start
            // with a digit, and each definition links back to its reference.
            Event::FootnoteReference(name) => {
                let len = footnotes.len();
                let n = *footnotes.entry(name.to_string()).or_insert(len + 1);
                let id = escape_html(&slugify(&name));
                out.push(Event::Html(
                    format!(
                        "<sup class=\"footnote-reference\"><a href=\"#fn-{id}\" id=\"fnref-{id}\" aria-label=\"註腳 {n}\">{n}</a></sup>"
                    )
                    .into(),
                ));
            }
            Event::Start(Tag::FootnoteDefinition(name)) => {
                let len = footnotes.len();
                let n = *footnotes.entry(name.to_string()).or_insert(len + 1);
                let id = escape_html(&slugify(&name));
                current_footnote = Some(id.clone());
                out.push(Event::Html(
                    format!("<div class=\"footnote-definition\" id=\"fn-{id}\"><span class=\"footnote-label\">{n}.</span><div class=\"footnote-body\">").into(),
                ));
            }
            Event::End(TagEnd::FootnoteDefinition) => {
                let id = current_footnote.take().unwrap_or_default();
                out.push(Event::Html(
                    format!("<a class=\"footnote-back\" href=\"#fnref-{id}\" aria-label=\"回到內文\">↩</a></div></div>\n").into(),
                ));
            }
            Event::Start(Tag::Table(a)) => {
                out.push(Event::Html(
                    "<div class=\"table-wrap\" tabindex=\"0\" role=\"group\" aria-label=\"表格(可左右捲動)\">".into(),
                ));
                out.push(Event::Start(Tag::Table(a)));
            }
            Event::End(TagEnd::Table) => {
                out.push(Event::End(TagEnd::Table));
                out.push(Event::Html("</div>".into()));
            }
            Event::Text(t) => {
                r.text.push_str(&t);
                out.push(Event::Text(t));
            }
            Event::Code(t) => {
                r.text.push_str(&t);
                out.push(Event::Code(t));
            }
            Event::SoftBreak | Event::HardBreak => {
                r.text.push(' ');
                out.push(ev);
            }
            Event::TaskListMarker(done) => {
                // Native disabled checkboxes have no label (axe "label" rule); use a labelled glyph.
                out.push(Event::Html(
                    if done {
                        "<span class=\"task task-done\" role=\"img\" aria-label=\"已完成\">✓</span>"
                    } else {
                        "<span class=\"task\" role=\"img\" aria-label=\"未完成\"></span>"
                    }
                    .into(),
                ));
            }
            Event::End(TagEnd::Paragraph) => {
                r.text.push('\n');
                out.push(ev);
            }
            other => out.push(other),
        }
    }
    html::push_html(&mut r.html, out.into_iter());
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_keep_cjk() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(slugify("  安裝 Rust 工具鏈 "), "安裝-rust-工具鏈");
        assert_eq!(slugify("!!!"), "");
    }

    #[test]
    fn headings_shift_and_toc() {
        let r = render("# A\n\n## B\n\n### C\n\n## B\n");
        assert!(r.html.contains("<h2 id=\"a\">A"));
        assert!(r.html.contains("<h3 id=\"b\">B"));
        assert!(r.html.contains("<h3 id=\"b-2\">B"));
        assert!(!r.html.contains("<h1"));
        assert_eq!(r.toc.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b", "b-2"]);
        assert_eq!(r.first_heading.as_deref(), Some("A"));
    }

    #[test]
    fn headings_no_shift_when_h2_min() {
        let r = render("## 第一節\n\n### 小節\n");
        assert!(r.html.contains("<h2 id=\"第一節\">"));
        assert_eq!(r.toc.len(), 2);
    }

    #[test]
    fn explicit_heading_id() {
        let r = render("## Install {#setup}\n");
        assert!(r.html.contains("<h2 id=\"setup\">"));
    }

    #[test]
    fn code_is_highlighted_and_escaped() {
        let r = render("```rust\nfn main() { let x = \"<b>\"; }\n```\n");
        assert!(r.has_code);
        assert!(r.html.contains("class=\"code-block\""));
        assert!(r.html.contains("hl-keyword") || r.html.contains("hl-storage"), "{}", r.html);
        assert!(r.html.contains("&lt;b&gt;"));
        assert!(!r.html.contains("<b>"));
        assert!(r.html.contains("aria-label=\"複製 Rust 程式碼\""));
        assert!(r.html.contains("tabindex=\"0\""));
    }

    #[test]
    fn code_title_and_unknown_lang() {
        let h = highlight_code("x", "toml title=\"Cargo.toml\"");
        assert!(h.contains("code-title\">Cargo.toml<"));
        let h = highlight_code("<x>", "nonexistent-lang");
        assert!(h.contains("&lt;x&gt;"));
        assert!(h.contains("code-lang\">nonexistent-lang<"));
        let h = highlight_code("echo hi", "sh");
        assert!(h.contains("code-lang\">Shell<"), "{h}");
        let h = highlight_code("const a: number = 1", "ts");
        assert!(h.contains("TypeScript"), "{h}");
        let h = highlight_code("a", "rust:src/lib.rs");
        assert!(h.contains("code-title\">src/lib.rs<"));
    }

    #[test]
    fn images_resolve_and_lazy() {
        let r = render("![一隻貓](images/cat.png \"貓\")\n");
        assert!(r.html.contains("src=\"/media/images/cat.png\""), "{}", r.html);
        assert!(r.html.contains("alt=\"一隻貓\""));
        assert!(r.html.contains("loading=\"lazy\""));
        assert_eq!(resolve_media_url("../media/a.png"), "/media/a.png");
        assert_eq!(resolve_media_url("https://x.com/a.png"), "https://x.com/a.png");
        assert_eq!(resolve_media_url("/static/a.png"), "/static/a.png");
    }

    #[test]
    fn tables_are_scrollable_regions() {
        let r = render("| a | b |\n|---|---|\n| 1 | 2 |\n");
        assert!(r.html.contains("<div class=\"table-wrap\" tabindex=\"0\""));
        assert!(r.html.contains("</table>\n</div>") || r.html.contains("</table></div>"), "{}", r.html);
    }

    #[test]
    fn external_links_get_rel() {
        let r = render("[x](https://example.com) [y](/posts/a)");
        assert!(r.html.contains("rel=\"noopener noreferrer\""));
        assert!(r.html.contains("<a href=\"/posts/a\">y</a>"));
    }

    #[test]
    fn footnotes_have_prefixed_ids_and_backlinks() {
        let r = render("文字[^note] 與[^1]\n\n[^1]: 一\n[^note]: 二\n");
        assert!(r.html.contains("href=\"#fn-note\" id=\"fnref-note\" aria-label=\"註腳 1\">1<"), "{}", r.html);
        assert!(r.html.contains("href=\"#fn-1\" id=\"fnref-1\" aria-label=\"註腳 2\">2<"));
        assert!(r.html.contains("id=\"fn-note\"><span class=\"footnote-label\">1.</span>"));
        assert!(r.html.contains("href=\"#fnref-1\""));
        assert!(!r.html.contains("id=\"1\""));
    }

    #[test]
    fn task_list_markers_are_labelled() {
        let r = render("- [x] done\n- [ ] todo\n");
        assert!(r.html.contains("aria-label=\"已完成\""));
        assert!(r.html.contains("aria-label=\"未完成\""));
        assert!(!r.html.contains("<input"));
    }

    #[test]
    fn reading_time_and_words() {
        assert_eq!(reading_minutes("短文"), 1);
        let long = "字".repeat(1200);
        assert_eq!(reading_minutes(&long), 3);
        assert_eq!(word_count("hello world 你好"), 4);
    }
}
