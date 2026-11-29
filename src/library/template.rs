//! `{token}` handling for library rows.
//!
//! Only `{identifier}` is a token. Anything else in braces — `${HOME}`,
//! `awk '{print $1}'` — is ordinary text and passes through untouched.

/// The tokens chive fills in itself.
pub const BUILTINS: [&str; 4] = ["dest", "root", "home", "path"];

enum Piece<'a> {
    Text(&'a str),
    Token(&'a str),
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut literal_from = 0;
    let mut i = 0;
    while i < bytes.len() {
        let preceded_by_dollar = i > 0 && bytes[i - 1] == b'$';
        if bytes[i] == b'{' && !preceded_by_dollar {
            if let Some(len) = text[i + 1..].find('}') {
                let name = &text[i + 1..i + 1 + len];
                if is_identifier(name) {
                    if literal_from < i {
                        out.push(Piece::Text(&text[literal_from..i]));
                    }
                    out.push(Piece::Token(name));
                    i += len + 2;
                    literal_from = i;
                    continue;
                }
            }
        }
        i += 1;
    }
    if literal_from < text.len() {
        out.push(Piece::Text(&text[literal_from..]));
    }
    out
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Every token in `text`, in order.
pub fn tokens(text: &str) -> Vec<&str> {
    pieces(text)
        .into_iter()
        .filter_map(|p| match p {
            Piece::Token(name) => Some(name),
            Piece::Text(_) => None,
        })
        .collect()
}

/// The token `text` begins with, if it begins with one.
pub fn leading_token(text: &str) -> Option<&str> {
    match pieces(text).into_iter().next() {
        Some(Piece::Token(name)) => Some(name),
        _ => None,
    }
}

/// Replace each token `fill` has a value for; leave the rest as written.
pub fn expand(
    text: &str,
    fill: &mut dyn FnMut(&str) -> Result<Option<String>, String>,
) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    for piece in pieces(text) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Token(name) => match fill(name)? {
                Some(value) => out.push_str(&value),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            },
        }
    }
    Ok(out)
}

#[cfg(test)]
mod template_tests {
    use super::*;

    #[test]
    fn only_identifiers_in_braces_are_tokens() {
        assert_eq!(tokens("{root}/{repo}/.git"), ["root", "repo"]);
        assert_eq!(
            tokens("awk '{print $1}' ${HOME} {} {a b}"),
            Vec::<&str>::new()
        );
        assert_eq!(tokens("%{NAME} {abs}"), ["abs"]);
    }

    #[test]
    fn expansion_fills_known_tokens_and_keeps_the_rest_verbatim() {
        let mut fill = |name: &str| -> Result<Option<String>, String> {
            Ok((name == "dest").then(|| "/r/a b".to_string()))
        };
        assert_eq!(
            expand("cp ${HOME}/x '{dest}' {other}", &mut fill).unwrap(),
            "cp ${HOME}/x '/r/a b' {other}"
        );
    }

    #[test]
    fn a_filler_can_refuse() {
        let mut fill =
            |_: &str| -> Result<Option<String>, String> { Err("no such value".to_string()) };
        assert_eq!(expand("{url}", &mut fill), Err("no such value".to_string()));
    }

    #[test]
    fn the_leading_token_is_only_one_at_the_very_start() {
        assert_eq!(leading_token("{package}@latest"), Some("package"));
        assert_eq!(leading_token("--name={package}"), None);
        assert_eq!(leading_token("plain"), None);
    }
}
