//! Luau source without its comments, so an id that is only written in one
//! isn't taken for an id the script uses.

/// `source` with every `--` comment, long ones included, left out. Strings
/// are kept whole, whatever they hold.
pub(super) fn without_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut kept = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'-' if bytes.get(at + 1) == Some(&b'-') => {
                out.push_str(&source[kept..at]);
                let body = at + 2;
                at = match long_open(bytes, body) {
                    Some(level) => long_end(source, body, level),
                    None => source[body..]
                        .find('\n')
                        .map_or(source.len(), |line| body + line),
                };
                kept = at;
            }
            b'[' => {
                at = match long_open(bytes, at) {
                    Some(level) => long_end(source, at, level),
                    None => at + 1,
                };
            }
            quote @ (b'"' | b'\'' | b'`') => {
                at += 1;
                while at < bytes.len() && bytes[at] != quote && bytes[at] != b'\n' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    out.push_str(&source[kept..]);
    out
}

/// How many `=` the long bracket opening at `at` has, if one does.
fn long_open(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = bytes.get(at..)?.strip_prefix(b"[")?;
    let level = rest.iter().take_while(|&&b| b == b'=').count();
    (rest.get(level) == Some(&b'[')).then_some(level)
}

/// Where the long bracket opened at `at` ends; an open one runs to the end.
fn long_end(source: &str, at: usize, level: usize) -> usize {
    let close = format!("]{}]", "=".repeat(level));
    source[at..]
        .find(&close)
        .map_or(source.len(), |found| at + found + close.len())
}

#[cfg(test)]
mod tests {
    use super::without_comments;

    #[test]
    fn line_and_long_comments_go_and_code_stays() {
        assert_eq!(without_comments("a = 1 -- one\nb = 2"), "a = 1 \nb = 2");
        assert_eq!(without_comments("a --[[ x\ny ]] b"), "a  b");
        assert_eq!(without_comments("a --[==[ ]] ]=] ]==] b"), "a  b");
        assert_eq!(without_comments("a --[[ never closed"), "a ");
    }

    #[test]
    fn two_dashes_in_a_string_are_no_comment() {
        for source in [
            r#"s = "a -- b" .. 'c\'-- d'"#,
            "s = [[ -- in ]] .. [=[ -- too ]=]",
            "s = `é -- {n}` t = a[1]",
        ] {
            assert_eq!(without_comments(source), source);
        }
    }
}
