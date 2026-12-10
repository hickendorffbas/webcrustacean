use crate::tracking_iterator::TrackingIterator;


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(PartialEq)]
pub struct CssTokenWithLocation {
    pub css_token: CssToken,
    pub line: u32,
    pub character: u32
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(PartialEq)]
pub enum CssToken {
    Identifier(String),
    #[allow(unused)] StringLiteral(String), //TODO: implement
    AtRule(String, String),
    Function(String),

    OpenBrace,
    CloseBrace,
    OpenParenthesis,
    CloseParenthesis,

    Dot,
    Plus,
    Greater,
    Tilde,
    Semicolon,
    And,
    Comma,
    Colon,
    DoubleColon,
    Hash,
    ExclamationMark,

    Whitespace,
}


pub fn lex_css(document: &str, starting_line: u32, starting_char_idx: u32) -> Vec<CssTokenWithLocation> {
    let mut tokens = Vec::new();

    let mut css_iterator = TrackingIterator {
        iter: document.chars().peekable(),
        current_line: starting_line,
        current_char: starting_char_idx,
    };

    while css_iterator.has_next() {
        lex_css_block(&mut css_iterator, &mut tokens);
    }

    return tokens;
}


fn make_token(css_iterator: &mut TrackingIterator, token: CssToken) -> CssTokenWithLocation {
    return CssTokenWithLocation { css_token: token, line: css_iterator.current_line, character: css_iterator.current_char };
}


fn lex_css_block(css_iterator: &mut TrackingIterator, tokens: &mut Vec<CssTokenWithLocation>) {
    let mut buffer = String::new();
    let mut in_comment = false;
    let mut last_token_was_whitespace = false;

    'main_loop: while css_iterator.has_next() {

        if in_comment {
            if css_iterator.peek().is_some() {
                match css_iterator.peek().unwrap() {
                    '*' => {
                        css_iterator.next(); //eat the *
                        if css_iterator.peek() == Some(&'/') {
                            css_iterator.next(); //eat the /
                            in_comment = false;
                            continue 'main_loop
                        }
                    },
                    _ => {
                        //Skip the content in the comment
                        css_iterator.next();
                    }
                }
            }
        } else {
            if css_iterator.peek().is_some() {
                match css_iterator.peek().unwrap() {
                    '/' => {
                        css_iterator.next(); //eat the /
                        if css_iterator.peek() == Some(&'*') {
                            css_iterator.next(); //eat the *
                            in_comment = true;
                        } else {
                            buffer.push('/');
                        }
                    }
                    _ => {}
                }
            }
        }
        if in_comment {
            continue 'main_loop
        }

        match css_iterator.next() {

            '\\' => {
                last_token_was_whitespace = true;
                if css_iterator.has_next() {
                    buffer.push(css_iterator.next());
                }
            },

            char @ ('{' | '}' | '(' | ')' | '+' | '>' | ',' | ';' | '~' | '#' | '!' | '&') => {
                last_token_was_whitespace = false;

                if char == '(' && !buffer.is_empty() {
                    tokens.push(make_token(css_iterator, CssToken::Function(buffer.clone())));
                    buffer.clear();
                }

                if !buffer.is_empty() {
                    tokens.push(make_token(css_iterator, CssToken::Identifier(buffer.clone())));
                    buffer.clear();
                }

                match char {
                    '{' => tokens.push(make_token(css_iterator, CssToken::OpenBrace)),
                    '}' => tokens.push(make_token(css_iterator, CssToken::CloseBrace)),
                    '(' => tokens.push(make_token(css_iterator, CssToken::OpenParenthesis)),
                    ')' => tokens.push(make_token(css_iterator, CssToken::CloseParenthesis)),
                    '+' => tokens.push(make_token(css_iterator, CssToken::Plus)),
                    '>' => tokens.push(make_token(css_iterator, CssToken::Greater)),
                    ',' => tokens.push(make_token(css_iterator, CssToken::Comma)),
                    ';' => tokens.push(make_token(css_iterator, CssToken::Semicolon)),
                    '~' => tokens.push(make_token(css_iterator, CssToken::Tilde)),
                    '#' => tokens.push(make_token(css_iterator, CssToken::Hash)),
                    '!' => tokens.push(make_token(css_iterator, CssToken::ExclamationMark)),
                    '&' => tokens.push(make_token(css_iterator, CssToken::And)),

                    _ => {
                        panic!("invalid state");
                    }
                }
            },
            ':' => {
                if !buffer.is_empty() {
                    tokens.push(make_token(css_iterator, CssToken::Identifier(buffer.clone())));
                    buffer.clear();
                }

                last_token_was_whitespace = false;
                if css_iterator.peek() == Some(&':') {
                    css_iterator.next();
                    tokens.push(make_token(css_iterator, CssToken::DoubleColon));
                } else {
                    tokens.push(make_token(css_iterator, CssToken::Colon));
                }
            },
            '.' => {
                last_token_was_whitespace = false;
                if css_iterator.has_next() && (*(css_iterator.peek().unwrap())).is_ascii_digit() {
                    buffer.push('.');  //This dot is part of a number
                } else {
                    if !buffer.is_empty() {
                        tokens.push(make_token(css_iterator, CssToken::Identifier(buffer.clone())));
                        buffer.clear();
                    }

                    tokens.push(make_token(css_iterator, CssToken::Dot));
                }
            },
            quote @ ('"' | '\'') => {
                last_token_was_whitespace = false;

                //TODO: strings should become a string literal token, for now we lex like this so we at least don't interpret the symbols in it.
                buffer.push(quote);
                while css_iterator.has_next() {
                    let char = css_iterator.next();
                    buffer.push(char);
                    if char == '\\' && css_iterator.has_next() {
                        buffer.push(css_iterator.next());
                    } else if char == quote {
                        break;
                    }
                }
            },
            ' ' | '\t' | '\n' => {
                if !buffer.is_empty() {
                    tokens.push(make_token(css_iterator, CssToken::Identifier(buffer.clone())));
                    buffer.clear();
                }

                if !last_token_was_whitespace {
                    tokens.push(make_token(css_iterator, CssToken::Whitespace));
                    last_token_was_whitespace = true;
                }
            },
            '@' => {
                last_token_was_whitespace = false;

                let mut at_rule_name = String::new();
                while css_iterator.has_next() {
                    let next = *(css_iterator.peek().unwrap());
                    if next == ' ' || next == '{' || next == '(' {
                        break;
                    }
                    at_rule_name.push(css_iterator.next());
                }

                let mut rule_contents = String::new();
                while css_iterator.has_next() {
                    match css_iterator.peek().unwrap() {
                        '{' | ';' => break,
                        _ => {
                            rule_contents.push(css_iterator.next());
                        }
                    }
                };
                tokens.push(make_token(css_iterator, CssToken::AtRule(at_rule_name, rule_contents.trim().to_owned())));

                if css_iterator.peek().unwrap() == &';' {
                    //we can have a ; , which we consume, but we could also have another block, which we don't consume (that should be its own token)
                    css_iterator.next();
                }

            },
            char @ _ => {
                last_token_was_whitespace = false;
                buffer.push(char);
            }
        }
    }

    if !buffer.is_empty() {
        tokens.push(make_token(css_iterator, CssToken::Identifier(buffer)));
    }
}
