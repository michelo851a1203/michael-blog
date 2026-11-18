//! Minimal, forgiving front matter parser.
//!
//! ```md
//! ---
//! title: <文章標題>
//! description : <文章副標題>
//! date: 2026-11-18          (optional; defaults to the object's last-modified time)
//! updated: 2026-11-20       (optional)
//! tags: [rust, aws]         (optional; also "rust, aws")
//! cover: /media/cover.png   (optional; used for og:image)
//! draft: true               (optional; hides the post)
//! ---
//! ```
//!
//! Only flat `key: value` pairs are supported. Whitespace around the colon is allowed
//! (`description : xxx`), values may be quoted.
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset, format_description::well_known::Rfc3339, macros::format_description};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct FrontMatter {
    pub title: Option<String>,
    pub description: Option<String>,
    pub date: Option<OffsetDateTime>,
    pub updated: Option<OffsetDateTime>,
    pub tags: Vec<String>,
    pub cover: Option<String>,
    pub draft: bool,
    pub slug: Option<String>,
}

/// Splits `raw` into front matter and the Markdown body.
pub fn split(raw: &str) -> (FrontMatter, &str) {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let trimmed = text.trim_start_matches(['\n', '\r', ' ', '\t']);
    let Some(rest) = trimmed.strip_prefix("---") else {
        return (FrontMatter::default(), text);
    };
    // The opening fence must be alone on its line.
    let Some(nl) = rest.find('\n') else {
        return (FrontMatter::default(), text);
    };
    if !rest[..nl].trim().is_empty() {
        return (FrontMatter::default(), text);
    }
    let rest = &rest[nl + 1..];
    let mut offset = 0;
    let mut end = None;
    for line in rest.split_inclusive('\n') {
        let t = line.trim();
        if t == "---" || t == "..." {
            end = Some((offset, offset + line.len()));
            break;
        }
        offset += line.len();
    }
    let Some((fm_end, body_start)) = end else {
        return (FrontMatter::default(), text);
    };
    (parse_block(&rest[..fm_end]), &rest[body_start..])
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    let bytes = v.as_bytes();
    if v.len() >= 2
        && ((bytes[0] == b'"' && bytes[v.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[v.len() - 1] == b'\''))
    {
        v[1..v.len() - 1].replace("\\\"", "\"")
    } else {
        v.to_string()
    }
}

fn parse_block(block: &str) -> FrontMatter {
    let mut fm = FrontMatter::default();
    let mut lines = block.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        let key = key.trim().to_ascii_lowercase();
        let mut value = value.trim().to_string();
        // YAML style list on following lines:  tags:\n  - a\n  - b
        if value.is_empty() {
            let mut items = Vec::new();
            while let Some(next) = lines.peek() {
                let n = next.trim();
                if let Some(item) = n.strip_prefix("- ") {
                    items.push(unquote(item));
                    lines.next();
                } else {
                    break;
                }
            }
            if !items.is_empty() {
                value = items.join(",");
            }
        }
        match key.as_str() {
            "title" => fm.title = Some(unquote(&value)).filter(|s| !s.is_empty()),
            "description" | "subtitle" | "summary" => {
                fm.description = Some(unquote(&value)).filter(|s| !s.is_empty())
            }
            "date" | "published" => fm.date = parse_date(&unquote(&value)),
            "updated" | "lastmod" | "modified" => fm.updated = parse_date(&unquote(&value)),
            "tags" | "keywords" | "categories" => {
                let v = value.trim().trim_start_matches('[').trim_end_matches(']');
                fm.tags = v
                    .split([',', '、', ','])
                    .map(unquote)
                    .filter(|t| !t.is_empty())
                    .collect();
            }
            "cover" | "image" => fm.cover = Some(unquote(&value)).filter(|s| !s.is_empty()),
            "draft" => fm.draft = matches!(unquote(&value).to_ascii_lowercase().as_str(), "true" | "yes" | "1"),
            "slug" => fm.slug = Some(unquote(&value)).filter(|s| !s.is_empty()),
            _ => {}
        }
    }
    fm
}

/// Accepts RFC 3339, `YYYY-MM-DD HH:MM[:SS]` (assumed UTC+8, Taiwan) and `YYYY-MM-DD`.
pub fn parse_date(s: &str) -> Option<OffsetDateTime> {
    let s = s.trim();
    if let Ok(dt) = OffsetDateTime::parse(s, &Rfc3339) {
        return Some(dt);
    }
    let tw = UtcOffset::from_hms(8, 0, 0).ok()?;
    let s2 = s.replace('/', "-");
    if let Ok(dt) = PrimitiveDateTime::parse(&s2, format_description!("[year]-[month]-[day] [hour]:[minute]:[second]")) {
        return Some(dt.assume_offset(tw));
    }
    if let Ok(dt) = PrimitiveDateTime::parse(&s2, format_description!("[year]-[month]-[day] [hour]:[minute]")) {
        return Some(dt.assume_offset(tw));
    }
    let d = Date::parse(&s2, format_description!("[year]-[month padding:none]-[day padding:none]"))
        .or_else(|_| Date::parse(&s2, format_description!("[year]-[month]-[day]")))
        .ok()?;
    Some(PrimitiveDateTime::new(d, Time::MIDNIGHT).assume_offset(tw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_user_format_with_space_before_colon() {
        let raw = "---\ntitle: 我的第一篇\ndescription : 副標題: 含冒號\n---\n# Hello\n";
        let (fm, body) = split(raw);
        assert_eq!(fm.title.as_deref(), Some("我的第一篇"));
        assert_eq!(fm.description.as_deref(), Some("副標題: 含冒號"));
        assert_eq!(body, "# Hello\n");
    }

    #[test]
    fn handles_crlf_bom_and_quotes() {
        let raw = "\u{feff}---\r\ntitle: \"Quoted: yes\"\r\ntags: [rust, 'aws lambda']\r\ndraft: true\r\n---\r\nbody";
        let (fm, body) = split(raw);
        assert_eq!(fm.title.as_deref(), Some("Quoted: yes"));
        assert_eq!(fm.tags, vec!["rust", "aws lambda"]);
        assert!(fm.draft);
        assert_eq!(body, "body");
    }

    #[test]
    fn yaml_list_tags() {
        let (fm, _) = split("---\ntags:\n  - a\n  - b\ntitle: x\n---\n");
        assert_eq!(fm.tags, vec!["a", "b"]);
        assert_eq!(fm.title.as_deref(), Some("x"));
    }

    #[test]
    fn no_front_matter() {
        let (fm, body) = split("# Title\n\ntext");
        assert_eq!(fm, FrontMatter::default());
        assert_eq!(body, "# Title\n\ntext");
    }

    #[test]
    fn unterminated_front_matter_is_body() {
        let raw = "---\ntitle: x\nno end";
        let (fm, body) = split(raw);
        assert!(fm.title.is_none());
        assert_eq!(body, raw);
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("2026-11-18").unwrap().date().to_string(), "2026-11-18");
        assert_eq!(parse_date("2026/1/5").unwrap().date().to_string(), "2026-01-05");
        assert!(parse_date("2026-11-18T10:00:00Z").is_some());
        assert!(parse_date("2026-11-18 10:00").is_some());
        assert!(parse_date("yesterday").is_none());
    }
}
