#[cfg(target_os = "macos")]
use objc2_foundation::{
    NSMatchingOptions, NSRange, NSRegularExpression, NSRegularExpressionOptions, NSString,
};

#[cfg(target_os = "macos")]
pub fn clean(text: &str) -> String {
    let sound =
        r"(?:u+h+m*|u+m+|o{2,}h+|erm+)(?!\h+(?:huh|oh)\b)(?!\.[\p{L}\p{N}])(?=$|[\s,.;:!?…—–])";
    let pattern = format!(r"(?<![^\s,;:!?…—–]){sound}(?:[\h,.;:!?…—–]+{sound})*");
    let regex = NSRegularExpression::regularExpressionWithPattern_options_error(
        &NSString::from_str(&pattern),
        NSRegularExpressionOptions::CaseInsensitive,
    )
    .expect("hesitation regex");
    let s = NSString::from_str(text);
    let matches = regex.matchesInString_options_range(
        &s,
        NSMatchingOptions::empty(),
        NSRange::new(0, s.length()),
    );
    if matches.count() == 0 {
        return text.into();
    }
    // Foundation ranges are UTF-16 offsets. Every match begins and ends on a scalar boundary.
    let mut offsets = Vec::with_capacity(s.length() + 1);
    for (i, c) in text.char_indices() {
        offsets.push(i);
        if c.len_utf16() == 2 {
            offsets.push(i)
        }
    }
    offsets.push(text.len());
    let ranges = matches.iter().map(|m| {
        let r = m.range();
        (offsets[r.location], offsets[r.location + r.length])
    });
    repair(text, ranges)
}
fn repair(text: &str, ranges: impl Iterator<Item = (usize, usize)>) -> String {
    let newline = |c: char| {
        matches!(
            c,
            '\r' | '\n' | '\u{000b}' | '\u{000c}' | '\u{0085}' | '\u{2028}' | '\u{2029}'
        )
    };
    let pause = |c: char| c.is_whitespace() && !newline(c) || ",…—–".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in ranges {
        if start < cursor {
            continue;
        }
        out.push_str(&text[cursor..start]);
        out.truncate(out.trim_end_matches(pause).len());
        let beginning = out
            .chars()
            .next_back()
            .is_none_or(|c| newline(c) || ".!?".contains(c));
        let mut rest = &text[end..];
        loop {
            if let Some(t) = rest.strip_prefix("...") {
                rest = t;
                continue;
            }
            let Some(c) = rest.chars().next() else { break };
            if pause(c) || (beginning && ".!?;:".contains(c)) {
                rest = &rest[c.len_utf8()..]
            } else {
                break;
            }
        }
        if let (Some(l), Some(r)) = (out.chars().next_back(), rest.chars().next())
            && !newline(l)
            && !newline(r)
            && !".!?;:)]}".contains(r)
        {
            out.push(' ');
        }
        if beginning
            && let Some(c) = rest.chars().next()
            && c.is_lowercase()
            && rest
                .chars()
                .take_while(|c| c.is_alphabetic())
                .all(char::is_lowercase)
        {
            out.extend(c.to_uppercase());
            rest = &rest[c.len_utf8()..];
        }
        cursor = text.len() - rest.len();
    }
    out.push_str(&text[cursor..]);
    out
}
#[cfg(not(target_os = "macos"))]
pub fn clean(text: &str) -> String {
    fn sound(word: &str) -> bool {
        let w = word.to_ascii_lowercase();
        let u = w.trim_start_matches('u');
        let oh = w.trim_start_matches('o');
        (u.len() < w.len()
            && !u.is_empty()
            && (u.trim_matches('m').is_empty()
                || u.starts_with('h') && u.trim_start_matches('h').trim_matches('m').is_empty()))
            || (w.len() - oh.len() >= 2 && !oh.is_empty() && oh.trim_matches('h').is_empty())
            || w.strip_prefix("er")
                .is_some_and(|s| !s.is_empty() && s.trim_matches('m').is_empty())
    }
    let separator = |c: char| c.is_whitespace() || ",.;:!?…—–".contains(c);
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0;
    while cursor < text.len() {
        let tail = &text[cursor..];
        let len = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
        if len == 0 {
            cursor += tail.chars().next().unwrap().len_utf8();
            continue;
        }
        let start = cursor;
        cursor += len;
        let before = text[..start].chars().next_back();
        let after = &text[cursor..];
        if before.is_some_and(|c| !separator(c) || c == '.')
            || after.starts_with(|c: char| !separator(c))
            || !sound(&text[start..cursor])
            || after
                .strip_prefix('.')
                .is_some_and(|s| s.starts_with(char::is_alphanumeric))
        {
            continue;
        }
        let next = after
            .trim_start_matches([' ', '\t'])
            .split(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or("");
        if next.eq_ignore_ascii_case("huh") || next.eq_ignore_ascii_case("oh") {
            continue;
        }
        if let Some(last) = spans.last_mut()
            && text[last.1..start]
                .chars()
                .all(|c| separator(c) && !matches!(c, '\n' | '\r'))
        {
            last.1 = cursor;
        } else {
            spans.push((start, cursor));
        }
    }
    repair(text, spans.into_iter())
}
#[cfg(not(target_os = "macos"))]
pub fn automatic_paste(text: &str) -> String {
    text.split(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}
#[cfg(target_os = "macos")]
pub fn automatic_paste(text: &str) -> String {
    use objc2_foundation::NSCharacterSet;
    let control = NSCharacterSet::controlCharacterSet();
    let newline = NSCharacterSet::newlineCharacterSet();
    text.split(|c: char| {
        control.longCharacterIsMember(c as u32) || newline.longCharacterIsMember(c as u32)
    })
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
    .trim()
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repairs_only_hesitations() {
        for (input, expected) in [
            (
                "Um, send, uh, the link, ooh, tomorrow.",
                "Send the link tomorrow.",
            ),
            ("Uhhh... umm, is it ready, erm?", "Is it ready?"),
            (
                "First line. Uh.\nOoh, next line.",
                "First line.\nNext line.",
            ),
            (
                "Use—uh—the café.  Keep  this spacing.",
                "Use the café.  Keep  this spacing.",
            ),
            ("Um, iPhone or eBay?", "iPhone or eBay?"),
            ("বলুন, uh, আবার।", "বলুন আবার।"),
            ("Uh, um… Ooh!", ""),
            ("🎉, uh, done.", "🎉 done."),
        ] {
            assert_eq!(clean(input), expected)
        }
        let text =
            "Uh-oh. Uh huh. Uh-huh. Oh, I like this album. Say “um” or type `uh`. See um.com.";
        assert_eq!(clean(text), text);
    }
    #[test]
    fn safe_automatic_paste() {
        assert_eq!(
            automatic_paste("List files\r\nthen explain\x1bthe result\n"),
            "List files then explain the result"
        );
    }
}
