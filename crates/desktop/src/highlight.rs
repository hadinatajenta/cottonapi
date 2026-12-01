use eframe::egui::{text::LayoutJob, Color32, FontId, TextFormat};

#[derive(Debug, Clone, Copy)]
pub struct HighlightColors {
    pub key: Color32,
    pub string: Color32,
    pub number: Color32,
    pub keyword: Color32,
    pub punct: Color32,
    pub text: Color32,
    pub comment: Color32,
    pub variable: Color32,
}

pub fn highlight_json(text: &str, font: FontId, colors: HighlightColors) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut pos = 0usize;

    while pos < text.len() {
        let rest = &text[pos..];

        if let Some(var_len) = find_variable_token_len(rest) {
            append_span(&mut job, &rest[..var_len], &font, colors.variable);
            pos += var_len;
            continue;
        }

        if rest.starts_with("//") {
            let len = rest.find('\n').unwrap_or(rest.len());
            append_span(&mut job, &rest[..len], &font, colors.comment);
            pos += len;
            continue;
        }

        if rest.starts_with("/*") {
            let len = rest
                .find("*/")
                .map(|idx| idx + 2)
                .unwrap_or(rest.len());
            append_span(&mut job, &rest[..len], &font, colors.comment);
            pos += len;
            continue;
        }

        let ch = rest.chars().next().expect("non-empty rest");
        if ch.is_whitespace() {
            let len = take_while_len(rest, char::is_whitespace);
            append_span(&mut job, &rest[..len], &font, colors.text);
            pos += len;
            continue;
        }

        if ch == '"' {
            let end = scan_quoted_json_string(rest);
            let after = rest[end..].trim_start();
            let base_color = if after.starts_with(':') {
                colors.key
            } else {
                colors.string
            };
            append_with_variables(&mut job, &rest[..end], &font, base_color, colors.variable);
            pos += end;
            continue;
        }

        if matches!(ch, '{' | '}' | '[' | ']' | ':' | ',') {
            let len = ch.len_utf8();
            append_span(&mut job, &rest[..len], &font, colors.punct);
            pos += len;
            continue;
        }

        if ch == '-' || ch.is_ascii_digit() {
            let len = scan_json_number_len(rest);
            if len > 0 {
                append_span(&mut job, &rest[..len], &font, colors.number);
                pos += len;
                continue;
            }
        }

        if ch.is_ascii_alphabetic() {
            let len = take_while_len(rest, |c| c.is_ascii_alphanumeric() || c == '_');
            let ident = &rest[..len];
            let color = match ident {
                "true" | "false" | "null" => colors.keyword,
                _ => colors.text,
            };
            append_span(&mut job, ident, &font, color);
            pos += len;
            continue;
        }

        let len = ch.len_utf8();
        append_span(&mut job, &rest[..len], &font, colors.text);
        pos += len;
    }

    job
}

pub fn highlight_xml(text: &str, font: FontId, colors: HighlightColors) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut pos = 0usize;

    while pos < text.len() {
        let rest = &text[pos..];

        if let Some(var_len) = find_variable_token_len(rest) {
            append_span(&mut job, &rest[..var_len], &font, colors.variable);
            pos += var_len;
            continue;
        }

        if rest.starts_with("<!--") {
            let len = rest
                .find("-->")
                .map(|idx| idx + 3)
                .unwrap_or(rest.len());
            append_span(&mut job, &rest[..len], &font, colors.comment);
            pos += len;
            continue;
        }

        if rest.starts_with("<![CDATA[") {
            let len = rest
                .find("]]>")
                .map(|idx| idx + 3)
                .unwrap_or(rest.len());
            append_span(&mut job, &rest[..len], &font, colors.string);
            pos += len;
            continue;
        }

        if rest.starts_with('<') {
            let tag_len = tokenize_xml_tag(&mut job, rest, &font, &colors);
            pos += tag_len;
            continue;
        }

        let next_lt = rest.find('<').unwrap_or(rest.len());
        let next_var = rest.find("{{").unwrap_or(rest.len());
        let chunk_len = next_lt.min(next_var).max(
            rest.chars()
                .next()
                .map(|c| c.len_utf8())
                .unwrap_or(0),
        );
        append_span(&mut job, &rest[..chunk_len], &font, colors.text);
        pos += chunk_len;
    }

    job
}

pub fn highlight_plain(text: &str, font: FontId, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job
}

fn append_span(job: &mut LayoutJob, text: &str, font: &FontId, color: Color32) {
    if text.is_empty() {
        return;
    }
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color,
            ..Default::default()
        },
    );
}

fn append_with_variables(
    job: &mut LayoutJob,
    text: &str,
    font: &FontId,
    base_color: Color32,
    variable_color: Color32,
) {
    let mut pos = 0usize;
    while pos < text.len() {
        let rest = &text[pos..];
        if let Some(open_rel) = rest.find("{{") {
            if open_rel > 0 {
                append_span(job, &rest[..open_rel], font, base_color);
                pos += open_rel;
                continue;
            }
            if let Some(var_len) = find_variable_token_len(rest) {
                append_span(job, &rest[..var_len], font, variable_color);
                pos += var_len;
                continue;
            }
            append_span(job, "{{", font, base_color);
            pos += 2;
        } else {
            append_span(job, rest, font, base_color);
            break;
        }
    }
}

fn find_variable_token_len(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix("{{")?;
    let end = after.find("}}")?;
    if after[..end].contains('\n') {
        return None;
    }
    Some(2 + end + 2)
}

fn take_while_len(rest: &str, mut pred: impl FnMut(char) -> bool) -> usize {
    let mut len = 0usize;
    for ch in rest.chars() {
        if pred(ch) {
            len += ch.len_utf8();
        } else {
            break;
        }
    }
    len
}

fn scan_quoted_json_string(rest: &str) -> usize {
    let mut iter = rest.char_indices();
    let _ = iter.next(); // opening '"'
    let mut escaped = false;
    for (idx, ch) in iter {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return idx + ch.len_utf8();
        }
    }
    rest.len()
}

fn scan_json_number_len(rest: &str) -> usize {
    let mut len = 0usize;
    let mut chars = rest.chars().peekable();
    if chars.peek() == Some(&'-') {
        len += 1;
        chars.next();
        if !chars.peek().is_some_and(|c| c.is_ascii_digit()) {
            return 0;
        }
    }
    for ch in chars {
        if ch.is_ascii_digit() || matches!(ch, '.' | 'e' | 'E' | '+' | '-') {
            len += ch.len_utf8();
        } else {
            break;
        }
    }
    len
}

fn tokenize_xml_tag(
    job: &mut LayoutJob,
    rest: &str,
    font: &FontId,
    colors: &HighlightColors,
) -> usize {
    let mut pos = 0usize;
    append_span(job, "<", font, colors.punct);
    pos += 1;

    if rest[pos..].starts_with('/') || rest[pos..].starts_with('?') || rest[pos..].starts_with('!') {
        let ch = rest[pos..].chars().next().expect("non-empty");
        let len = ch.len_utf8();
        append_span(job, &rest[pos..pos + len], font, colors.punct);
        pos += len;
    }

    let name_len = take_while_len(&rest[pos..], |c| {
        !c.is_whitespace() && !matches!(c, '>' | '/' | '=' | '?')
    });
    if name_len > 0 {
        append_span(job, &rest[pos..pos + name_len], font, colors.keyword);
        pos += name_len;
    }

    while pos < rest.len() {
        let sub = &rest[pos..];
        if let Some(var_len) = find_variable_token_len(sub) {
            append_span(job, &sub[..var_len], font, colors.variable);
            pos += var_len;
            continue;
        }
        let ch = sub.chars().next().expect("non-empty");
        if ch.is_whitespace() {
            let len = take_while_len(sub, char::is_whitespace);
            append_span(job, &sub[..len], font, colors.text);
            pos += len;
            continue;
        }
        if ch == '>' {
            append_span(job, ">", font, colors.punct);
            pos += 1;
            break;
        }
        if matches!(ch, '/' | '=' | '?') {
            let len = ch.len_utf8();
            append_span(job, &sub[..len], font, colors.punct);
            pos += len;
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let mut end = quote.len_utf8();
            for (idx, qch) in sub[end..].char_indices() {
                if qch == quote {
                    end += idx + qch.len_utf8();
                    break;
                }
            }
            if end == quote.len_utf8() {
                // Unterminated quote: scan to end or '>'
                end = sub.find('>').unwrap_or(sub.len());
            }
            append_with_variables(job, &sub[..end], font, colors.string, colors.variable);
            pos += end;
            continue;
        }

        let attr_len = take_while_len(sub, |c| {
            !c.is_whitespace() && !matches!(c, '>' | '/' | '=' | '"' | '\'' | '?')
        });
        if attr_len > 0 {
            append_with_variables(job, &sub[..attr_len], font, colors.key, colors.variable);
            pos += attr_len;
        } else {
            let len = ch.len_utf8();
            append_span(job, &sub[..len], font, colors.text);
            pos += len;
        }
    }

    pos
}

#[cfg(test)]
mod tests {
    use super::{highlight_json, highlight_plain, highlight_xml, HighlightColors};
    use eframe::egui::{Color32, FontId};

    fn test_colors() -> HighlightColors {
        HighlightColors {
            key: Color32::from_rgb(1, 1, 1),
            string: Color32::from_rgb(2, 2, 2),
            number: Color32::from_rgb(3, 3, 3),
            keyword: Color32::from_rgb(4, 4, 4),
            punct: Color32::from_rgb(5, 5, 5),
            text: Color32::from_rgb(6, 6, 6),
            comment: Color32::from_rgb(7, 7, 7),
            variable: Color32::from_rgb(8, 8, 8),
        }
    }

    fn reconstruct(job: &eframe::egui::text::LayoutJob) -> String {
        let mut rebuilt = String::new();
        for section in &job.sections {
            rebuilt.push_str(&job.text[section.byte_range.clone()]);
        }
        rebuilt
    }

    #[test]
    fn json_highlighting_preserves_exact_text_and_unicode() {
        let colors = test_colors();
        let input = "{\n  \"greeting\": \"héllo {{name}} 👋\",\n  \"count\": -42.5,\n  \"ok\": true,\n  \"var\": {{raw_val}}\n}";
        let job = highlight_json(input, FontId::monospace(13.0), colors);

        assert_eq!(job.text, input);
        assert_eq!(reconstruct(&job), input);

        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "\"greeting\"" && s.format.color == colors.key
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "{{name}}" && s.format.color == colors.variable
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "-42.5" && s.format.color == colors.number
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "true" && s.format.color == colors.keyword
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "{{raw_val}}" && s.format.color == colors.variable
        }));
    }

    #[test]
    fn xml_highlighting_preserves_exact_text_and_tokens() {
        let colors = test_colors();
        let input = "<!-- note -->\n<user id=\"{{uid}}\" active='true'>こんにちは {{user}}</user>";
        let job = highlight_xml(input, FontId::monospace(13.0), colors);

        assert_eq!(job.text, input);
        assert_eq!(reconstruct(&job), input);

        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "<!-- note -->" && s.format.color == colors.comment
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "user" && s.format.color == colors.keyword
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "id" && s.format.color == colors.key
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "{{uid}}" && s.format.color == colors.variable
        }));
        assert!(job.sections.iter().any(|s| {
            &job.text[s.byte_range.clone()] == "{{user}}" && s.format.color == colors.variable
        }));
    }

    #[test]
    fn plain_highlighting_preserves_exact_text() {
        let colors = test_colors();
        let input = "plain text 123";
        let job = highlight_plain(input, FontId::monospace(12.0), colors.text);
        assert_eq!(job.text, input);
        assert_eq!(reconstruct(&job), input);
    }
}
