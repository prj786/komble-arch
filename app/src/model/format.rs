//! Numbers and text the way the Svelte page wrote them (`utils.js`, and
//! `toLocaleString` for counts in en-US).

/// "2.1 GB", "84 KB": decimal units, one decimal under 10, a no-break space
/// before the unit (the writing guide); "" for nothing (`formatBytes`).
pub fn format_bytes(n: u64) -> String {
    if n == 0 {
        return String::new();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1000.0 && i < UNITS.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    let digits = if v < 10.0 && i > 0 { 1 } else { 0 };
    format!("{:.*}\u{a0}{}", digits, v, UNITS[i])
}

/// 1234 → "1,234" (en-US grouping, what `toLocaleString()` printed).
pub fn count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "s" when `n` is not one.
pub fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// HTML to one line of plain text (`stripHtml`): tags dropped, the common
/// entities decoded, runs of white space made one.
pub fn strip_html(html: &str) -> String {
    let text = strip_tags(html, false);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// HTML to text that keeps its paragraphs (`stripHtml(html, true)`): `<br>`,
/// `</p>`, `</div>`, `</li>` become line breaks, at most one empty line.
pub fn strip_html_keep_breaks(html: &str) -> String {
    let text = strip_tags(html, true);
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out.trim().to_string()
}

fn strip_tags(html: &str, breaks: bool) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&decode_entities(&rest[..lt]));
        let Some(gt) = rest[lt..].find('>') else {
            out.push_str(&decode_entities(&rest[lt..]));
            return out;
        };
        let tag = rest[lt + 1..lt + gt].trim().to_ascii_lowercase();
        if breaks {
            let name = tag.trim_end_matches('/').trim();
            if matches!(name, "br" | "/p" | "/div" | "/li") || name.starts_with("br ") {
                out.push('\n');
            }
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(&decode_entities(rest));
    out
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_follow_the_writing_guide() {
        assert_eq!(format_bytes(0), "");
        assert_eq!(format_bytes(512), "512\u{a0}B");
        assert_eq!(format_bytes(84_000), "84\u{a0}KB");
        assert_eq!(format_bytes(2_100_000_000), "2.1\u{a0}GB");
        assert_eq!(format_bytes(619_118_833), "619\u{a0}MB");
    }

    #[test]
    fn counts_are_grouped() {
        assert_eq!(count(9), "9");
        assert_eq!(count(1234), "1,234");
        assert_eq!(count(14602), "14,602");
        assert_eq!(count(1_000_000), "1,000,000");
    }

    #[test]
    fn html_becomes_one_line_or_paragraphs() {
        assert_eq!(
            strip_html("<p>Free &amp; <b>open</b></p>\n  editor"),
            "Free & open editor"
        );
        assert_eq!(
            strip_html_keep_breaks("One<br>Two</p><p>Three"),
            "One\nTwo\nThree"
        );
    }
}
