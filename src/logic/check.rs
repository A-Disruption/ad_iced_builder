//! Looks at a piece of Rust someone typed in, before it goes between other
//! code. Whether it makes sense is for the compiler to say; this is about what
//! would upset everything around it, so that nobody could tell where it went
//! wrong.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// A name, a word of the language or a number.
    Name,
    /// Text or a character, with its quotes.
    Text,
    Comment,
    /// Anything else, one character at a time.
    Mark,
}

/// Takes the first piece off some code. The last one says whether it ends
/// where it should.
fn first(code: &str) -> Option<(Token, usize, bool)> {
    let start = code.chars().next()?;
    let quoted = |mark: char| {
        let mut escaped = false;
        code[1..]
            .char_indices()
            .find(|(_, c)| {
                let ends = *c == mark && !escaped;
                escaped = *c == '\\' && !escaped;
                ends
            })
            .map(|(at, _)| at + 2)
    };
    Some(match start {
        '"' => match quoted('"') {
            Some(end) => (Token::Text, end, true),
            None => (Token::Text, code.len(), false),
        },
        '\'' => {
            // A lifetime has no second quote.
            let mut after = code[1..].chars();
            let character = match after.next() {
                Some('\\') => true,
                Some(_) => after.next() == Some('\''),
                None => false,
            };
            match quoted('\'').filter(|_| character) {
                Some(end) => (Token::Text, end, true),
                None => (Token::Mark, 1, true),
            }
        }
        '/' if code.starts_with("//") => {
            (Token::Comment, code.find('\n').unwrap_or(code.len()), true)
        }
        '/' if code.starts_with("/*") => match code.find("*/") {
            Some(end) => (Token::Comment, end + 2, true),
            None => (Token::Comment, code.len(), false),
        },
        c if c.is_alphanumeric() || c == '_' => {
            let end =
                code.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(code.len());
            (Token::Name, end, true)
        }
        c => (Token::Mark, c.len_utf8(), true),
    })
}

/// The pieces of some code, in order.
pub fn tokens(code: &str) -> impl Iterator<Item = (Token, &str)> {
    let mut rest = code;
    std::iter::from_fn(move || {
        let (token, end, _) = first(rest)?;
        let (piece, after) = rest.split_at(end);
        rest = after;
        Some((token, piece))
    })
}

/// Whether what is opened in a formula is closed in it, and it leaves room
/// for what comes after.
pub fn formula(code: &str) -> Result<(), String> {
    match tokens(code).any(|(token, _)| token == Token::Comment) {
        true => Err("A formula has no room for comments".to_string()),
        false => closed(code),
    }?;
    // As in `format!`.
    match code.rsplit_once(':') {
        Some((value, how))
            if !value.ends_with(':')
                && !how.trim().is_empty()
                && how.trim().chars().all(|c| "<>^+.?0123456789".contains(c)) =>
        {
            let value = value.trim();
            Err(format!("Say how it is written out like this: format!(\"{{:{}}}\", {value})", how.trim()))
        }
        _ => Ok(()),
    }
}

/// Some statements, ready to have others after them.
pub fn statements(code: &str) -> Result<String, String> {
    closed(code)?;
    let mut code = code.trim_end().to_string();
    // Lines are moved in to fit what is around them.
    if tokens(&code).any(|(token, piece)| token == Token::Text && piece.contains('\n')) {
        return Err("Write a line break in a text as \\n".to_string());
    }
    let mut at = 0;
    let mut last = None;
    for (token, piece) in tokens(&code) {
        at += piece.len();
        if token != Token::Comment && !piece.trim().is_empty() {
            last = Some((at, piece == ";" || piece == "}"));
        }
    }
    match last {
        None => return Err("There is no Rust in it yet".to_string()),
        Some((_, true)) => {}
        Some((end, false)) => code.insert(end, ';'),
    }
    Ok(code)
}

/// Whether everything that is opened is closed, in the right order.
pub fn closed(code: &str) -> Result<(), String> {
    let mut open = Vec::new();
    let mut rest = code;
    while let Some((token, end, ends)) = first(rest) {
        let piece = &rest[..end];
        rest = &rest[end..];
        if !ends {
            let what = if token == Token::Text { "text" } else { "comment" };
            return Err(format!("A {what} is not closed"));
        }
        match (token, piece) {
            (Token::Mark, "(") => open.push(")"),
            (Token::Mark, "[") => open.push("]"),
            (Token::Mark, "{") => open.push("}"),
            (Token::Mark, ")" | "]" | "}") => match open.pop() {
                Some(wanted) if wanted == piece => {}
                Some(wanted) => return Err(format!("There is a {piece} where a {wanted} belongs")),
                None => return Err(format!("There is one {piece} too many")),
            },
            _ => {}
        }
    }
    match open.pop() {
        Some(missing) => Err(format!("A {missing} is missing")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_leave_room_for_more() {
        for (code, wanted) in [
            ("a()", "a();"),
            ("a(); // done\n", "a(); // done"),
            ("a() // done", "a(); // done"),
            ("if a { b() }", "if a { b() }"),
        ] {
            assert_eq!(statements(code), Ok(wanted.to_string()));
        }
        for code in ["", " // later", "a(", "\"a\nb\""] {
            assert!(statements(code).is_err(), "{code}");
        }
    }

    #[test]
    fn what_is_open_has_to_be_closed() {
        for code in ["self.a(1)[2]", "\"(\"", "'('", "'\\''", "\"\\\"(\"", "&'a str", "'\"'", "a / b"]
        {
            assert_eq!(formula(code), Ok(()), "{code}");
        }
        for (code, why) in [
            ("(self.n", "A ) is missing"),
            ("self.n)", "There is one ) too many"),
            ("[1)", "There is a ) where a ] belongs"),
            ("\"abc", "A text is not closed"),
            ("\"abc\\\"", "A text is not closed"),
            ("1 // one", "A formula has no room for comments"),
        ] {
            assert_eq!(formula(code), Err(why.to_string()), "{code}");
        }
    }
}
