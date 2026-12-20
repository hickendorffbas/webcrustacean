use std::iter::Peekable;
use std::str::Chars;

use crate::tracking_iterator::TrackingIterator;


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(PartialEq)]
pub struct JsTokenWithLocation {
    pub token: JsToken,
    pub line: u32,
    pub character: u32,
    pub had_newline_before: bool,
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(Clone, PartialEq)]
pub enum JsToken {
    Number(f64),
    LiteralString(String),
    LiteralBoolean(bool),
    Identifier(String),
    RegexLiteral(String),
    TemplateLiteral(String),
    Dot,
    Ellipsis,
    Assign,
    Semicolon,
    OpenParenthesis,
    CloseParenthesis,
    OpenBrace,
    CloseBrace,
    OpenBracket,
    CloseBracket,
    Plus,
    Minus,
    Star,
    ForwardSlash,
    Comma,
    ExclamationMark,
    Colon,
    QuestionMark,
    NullishCoalescing,
    BitWiseOr,
    BitWiseXor,
    BitWiseAnd,
    BitWiseNot,
    Hash,
    LogicalAnd,
    LogicalOr,
    RightShift,
    LeftShift,
    UnsignedRightShift,
    Increment,
    Decrement,
    Remainder,
    Arrow,
    OptionalChainer,

    Bigger,
    Smaller,
    Equals,
    EqualsStrict,
    NotEquals,
    NotEqualsStrict,
    BiggerOrEqual,
    SmallerOrEqual,

    //compound assignment operators:
    CompoundAssignAdd,
    CompoundAssignMinus,
    CompoundAssignTimes,
    CompoundAssignDiv,
    CompoundAssignBitWiseOr,
    CompoundAssignBitWiseXor,
    CompoundAssignBitWiseAnd,
    CompoundAssignLogicalOr,
    CompoundAssignLogicalAnd,
    CompoundAssignNullishCoalescing,

    //all keywords:
    KeyWordVar,
    KeyWordLet,
    KeyWordConst,
    KeyWordFunction,
    KeyWordReturn,
    KeyWordIf,
    KeyWordElse,
    KeyWordNew,
    KeyWordWhile,
    KeyWordFor,
    KeyWordTypeOf,
    KeyWordIn,
    KeyWordTry,
    KeyWordCatch,
    KeyWordFinally,
    KeyWordThrow,
    KeyWordDelete,
    KeyWordVoid,
    KeyWordInstanceOf,
}


pub struct JsSourceIterator<'document> {
    //This is a trackingIterator wrapper that treats commented code as whitespace
    //    we do this so we can implement the comment logic in one place, without
    //    allocating new strings as we would do with a pre-process pass.

    pub iter: TrackingIterator<'document>,
    next: Option<char>,
    in_string_literal: bool,
    in_regex_literal: bool,
    in_template_literal: bool,
    new_line_pending: bool,
    new_line_while_peeking: bool,
}
impl <'document> JsSourceIterator<'document> {
    pub fn new(inner_iter: Peekable<Chars<'document>>, current_line: u32, current_char: u32) -> JsSourceIterator<'document> {
        let iter = TrackingIterator {
            iter: inner_iter,
            current_line,
            current_char,
        };
        return JsSourceIterator {
            iter,
            next: None,
            in_string_literal: false,
            in_regex_literal: false,
            in_template_literal: false,
            new_line_pending: false,
            new_line_while_peeking: false,
        }
    }
    pub fn has_next(&mut self) -> bool {
        self.skip_possible_comment();
        return self.next.is_some() || self.iter.has_next();
    }
    pub fn peek(&mut self) -> Option<char> {
        self.skip_possible_comment();
        if self.next.is_some() {
            return self.next;
        }
        return self.iter.peek().copied();
    }
    pub fn peek_second(&mut self) -> Option<char> {
        self.skip_possible_comment();
        if self.next.is_some() {
            return self.iter.peek().copied();
        }
        return None;
    }
    pub fn next(&mut self) -> char {
        self.skip_possible_comment();
        let next_char = if self.next.is_some() {
            let c = self.next;
            self.next = None;
            c.unwrap()
        } else {
            self.iter.next()
        };
        return next_char;
    }
    fn skip_possible_comment(&mut self) {
        if !self.iter.has_next() {
            return;
        }
        if self.next.is_none() {
            self.next = Some(self.iter.next());
        }
        if self.in_string_literal {
            return;
        }
        if self.in_regex_literal {
            return; //we are reading inside a literal regex, and // is just text to match there, not a comment
        }
        if self.in_template_literal {
            return; //double slash is allowed in inside ${} inside templates
        }

        if self.next == Some('/') && self.iter.peek() == Some(&'/') {
            while self.iter.has_next() && self.iter.peek() != Some(&'\n') {
                self.iter.next();
            }
            self.next = None;
        }

        if self.next == Some('/') && self.iter.peek() == Some(&'*') {
            loop {
                if !self.iter.has_next() {
                    self.next = None;
                    break;
                }
                self.next = Some(self.iter.next());
                if self.next == Some('\n') {
                    self.new_line_while_peeking = true;
                }
                if self.next == Some('*') && self.iter.peek() == Some(&'/') {
                    self.iter.next();
                    self.next = None;
                    break;
                }
            }
        }
    }
}


//TODO: this is a heuristic, it is wrong for the ")" of if/while/for and the "}" of a block, which should allow a regex after them
fn token_can_end_expression(token: &JsToken) -> bool {
    return matches!(token,
        JsToken::Number(_) | JsToken::LiteralString(_) | JsToken::LiteralBoolean(_) |
        JsToken::Identifier(_) | JsToken::RegexLiteral(_) |
        JsToken::CloseParenthesis | JsToken::CloseBracket | JsToken::CloseBrace |
        JsToken::Increment | JsToken::Decrement
    );
}


const REGEX_ALLOWED_FLAGS: &[char] = &['d', 'g', 'i', 'm', 's', 'u', 'v', 'y'];


pub fn lex_js(document: &str, starting_line: u32, starting_char_idx: u32) -> Vec<JsTokenWithLocation> {
    let mut tokens = Vec::new();

    let mut js_iterator = JsSourceIterator::new(document.chars().peekable(), starting_line, starting_char_idx);

    while js_iterator.has_next() {

        let next_char = js_iterator.peek().unwrap();

        if js_iterator.new_line_while_peeking {
            //This means there was a newline in the content we skipped while peeking (because of a block comment for example)
            js_iterator.new_line_while_peeking = false;
            js_iterator.new_line_pending = true;
        }

        if next_char == '\n' {
            js_iterator.next();
            js_iterator.new_line_pending = true;
            continue;
        }

        if js_iterator.has_next() && js_iterator.peek().unwrap().is_numeric() {
            tokens.push(lex_number(&mut js_iterator));
        }
        else if js_iterator.peek() == Some(' ') || js_iterator.peek() == Some('\t') || js_iterator.peek() == Some('\r') {
            eat_whitespace(&mut js_iterator);
        }
        else if js_iterator.peek() == Some('"') || js_iterator.peek() == Some('\'') {
            //TODO: this would also match "bla ' " , but by matching the ', not the corresponding "

            let token_line_pos = js_iterator.iter.current_line;
            let token_char_pos = js_iterator.iter.current_char;

            let quote_type_used = js_iterator.next();
            js_iterator.in_string_literal = true;

            let mut literal = String::new();
            let mut next_char_is_escaped = false;
            while js_iterator.has_next() && (js_iterator.peek().unwrap() != quote_type_used || next_char_is_escaped) {

                if js_iterator.peek() == Some('\\') && !next_char_is_escaped {
                    next_char_is_escaped = true;
                    js_iterator.next();
                    continue;
                } else {
                    next_char_is_escaped = false;
                }

                literal.push(js_iterator.next());
            }

            let token = JsTokenWithLocation { token: JsToken::LiteralString(literal), line: token_line_pos,
                                              character: token_char_pos, had_newline_before: js_iterator.new_line_pending };
            js_iterator.new_line_pending = false;
            tokens.push(token);
            js_iterator.next(); //eat the closing "
            js_iterator.in_string_literal = false;
        }
        else if js_iterator.peek() == Some('`') {
            tokens.push(lex_template_literal(&mut js_iterator));
        }
        else if js_iterator.peek() == Some('.') {
            if js_iterator.peek_second().unwrap().is_numeric() {
                tokens.push(lex_number(&mut js_iterator));
            } else {

                let token_line_pos = js_iterator.iter.current_line;
                let token_char_pos = js_iterator.iter.current_char;
                js_iterator.next();

                if js_iterator.peek() == Some('.') && js_iterator.peek_second() == Some('.') {
                    js_iterator.next();
                    js_iterator.next();
                    tokens.push(JsTokenWithLocation { token: JsToken::Ellipsis, line: token_line_pos, character: token_char_pos,
                                                      had_newline_before: js_iterator.new_line_pending });
                } else {
                    tokens.push(JsTokenWithLocation { token: JsToken::Dot, line: token_line_pos, character: token_char_pos,
                                                      had_newline_before: js_iterator.new_line_pending });
                }

                js_iterator.new_line_pending = false;
            }
        }
        else if js_iterator.peek() == Some('/') {
            //This is either a token on its own (for division), or it is the start of a literal regex. Figuring this out actually requires
            //  parsing rather then lexing. For now we rely on heuristics as described in
            //  https://stackoverflow.com/questions/5519596/when-parsing-javascript-what-determines-the-meaning-of-a-slash

            let last_token = Some(tokens.iter().last().unwrap().token.clone());
            let token_line_pos = js_iterator.iter.current_line;
            let token_char_pos = js_iterator.iter.current_char;

            if last_token.is_none() || (last_token.is_some() && !token_can_end_expression(&last_token.unwrap())) {
                js_iterator.in_regex_literal = true;
                let mut buffer = String::new();
                let mut escaped = false;
                let mut in_character_class = false;

                buffer.push(js_iterator.next());  // read the opening slash

                'literal_regex_parse: while js_iterator.has_next() {

                    let ch = js_iterator.next();
                    buffer.push(ch);

                    if escaped {
                        escaped = false;
                        continue;
                    }

                    match ch {
                        '\\' => { escaped = true; }
                        '[' => { in_character_class = true; }
                        ']' => { in_character_class = false; }
                        '/' if !in_character_class => {
                            while js_iterator.has_next() {
                                if let Some(flag) = js_iterator.peek() {
                                    if REGEX_ALLOWED_FLAGS.contains(&flag) {
                                        buffer.push(js_iterator.next());
                                    } else {
                                        break;
                                    }
                                }
                            }
                            break 'literal_regex_parse;
                        },
                        _ => {}
                    }
                }
                js_iterator.in_regex_literal = false;

                let token = JsTokenWithLocation { token: JsToken::RegexLiteral(buffer), line: token_line_pos,
                                                  character: token_char_pos, had_newline_before: js_iterator.new_line_pending };
                js_iterator.new_line_pending = false;
                tokens.push(token);

            } else {
                js_iterator.next();

                if js_iterator.has_next() {
                    match js_iterator.peek().unwrap() {
                        '=' => {
                            js_iterator.next();
                            let token = JsTokenWithLocation { token: JsToken::CompoundAssignDiv, line: token_line_pos,
                                                              character: token_char_pos, had_newline_before: js_iterator.new_line_pending };
                            js_iterator.new_line_pending = false;
                            tokens.push(token);
                            continue;
                        },
                        _ => {}
                    }
                }

                let token = JsTokenWithLocation { token: JsToken::ForwardSlash, line: token_line_pos,
                                                  character: token_char_pos, had_newline_before: js_iterator.new_line_pending };
                js_iterator.new_line_pending = false;
                tokens.push(token);
            }

        }
        else if js_iterator.peek().is_some() && is_valid_first_char_of_identifier(js_iterator.peek().unwrap()) {
            let mut identifier = String::new();

            let line = js_iterator.iter.current_line;
            let character = js_iterator.iter.current_char;

            while js_iterator.has_next() && is_valid_identifier_char(js_iterator.peek().unwrap()) {
                identifier.push(js_iterator.next());
            }

            if identifier == "var" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordVar, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "let" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordLet, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "const" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordConst, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "function" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordFunction, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "return" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordReturn, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "if" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordIf, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "else" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordElse, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "new" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordNew, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "while" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordWhile, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "for" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordFor, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "true" {
                tokens.push(JsTokenWithLocation { token: JsToken::LiteralBoolean(true), line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "false" {
                tokens.push(JsTokenWithLocation { token: JsToken::LiteralBoolean(false), line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "typeof" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordTypeOf, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "in" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordIn, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "try" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordTry, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "catch" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordCatch, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "finally" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordFinally, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "throw" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordThrow, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "delete" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordDelete, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "void" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordVoid, line, character, had_newline_before: js_iterator.new_line_pending });
            } else if identifier == "instanceof" {
                tokens.push(JsTokenWithLocation { token: JsToken::KeyWordInstanceOf, line, character, had_newline_before: js_iterator.new_line_pending });
            } else {
                tokens.push(JsTokenWithLocation { token: JsToken::Identifier(identifier), line, character, had_newline_before: js_iterator.new_line_pending });
            }
            js_iterator.new_line_pending = false;
        }
        else {
            //from here we parse hardcoded sets of chars as tokens, so any more complex tokens should have been handled before this point

            let line = js_iterator.iter.current_line;
            let character = js_iterator.iter.current_char;

            if js_iterator.peek().is_some() {
                let next_char = js_iterator.next();

                let token = match next_char {
                    '(' => { JsToken::OpenParenthesis }
                    ')' => { JsToken::CloseParenthesis }
                    '[' => { JsToken::OpenBracket }
                    ']' => { JsToken::CloseBracket }
                    '{' => { JsToken::OpenBrace }
                    '}' => { JsToken::CloseBrace }
                    ',' => { JsToken::Comma }
                    ':' => { JsToken::Colon }
                    ';' => { JsToken::Semicolon }
                    '%' => { JsToken::Remainder }
                    '~' => { JsToken::BitWiseNot }
                    '#' => { JsToken::Hash }
                    '>' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '>' => {
                                    js_iterator.next();
                                    if js_iterator.has_next() {
                                        match js_iterator.peek().unwrap() {
                                            '>' => { js_iterator.next(); JsToken::UnsignedRightShift }
                                            _ => { JsToken::RightShift }
                                        }
                                    } else {
                                        JsToken::RightShift
                                    }
                                },
                                '=' => { js_iterator.next(); JsToken::BiggerOrEqual }
                                _ => { JsToken::Bigger }
                            }
                        } else { JsToken::Bigger }
                    },
                    '<' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '<' => { js_iterator.next(); JsToken::LeftShift }
                                '=' => { js_iterator.next(); JsToken::SmallerOrEqual }
                                _ => { JsToken::Smaller }
                            }
                        } else { JsToken::Smaller }
                    },
                    '!' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '=' => {
                                    js_iterator.next();
                                    if js_iterator.has_next() {
                                        match js_iterator.peek().unwrap() {
                                            '=' => { js_iterator.next(); JsToken::NotEqualsStrict },
                                            _ => { JsToken::NotEquals },
                                        }
                                    } else {
                                        JsToken::NotEquals
                                    }
                                }
                                _ => { JsToken::ExclamationMark }
                            }
                        } else { JsToken::ExclamationMark }
                    },
                    '?' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '.' => {
                                    if !(js_iterator.peek_second().is_some() && js_iterator.peek_second().unwrap().is_ascii_digit()) {
                                        js_iterator.next();
                                        JsToken::OptionalChainer
                                    } else { JsToken::QuestionMark }
                                },
                                '?' => {
                                    js_iterator.next();
                                    if js_iterator.has_next() {
                                        match js_iterator.peek().unwrap() {
                                            '=' => { js_iterator.next(); JsToken::CompoundAssignNullishCoalescing },
                                            _ => { JsToken::NullishCoalescing }
                                        }
                                    } else { JsToken::NullishCoalescing }
                                },
                                _ => { JsToken::QuestionMark }
                            }
                        } else { JsToken::QuestionMark }
                    },
                    '^' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '=' => { js_iterator.next(); JsToken::CompoundAssignBitWiseXor }
                                _ => { JsToken::BitWiseXor }
                            }
                        } else { JsToken::BitWiseXor }
                    },
                    '+' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '=' => { js_iterator.next(); JsToken::CompoundAssignAdd }
                                '+' => { js_iterator.next(); JsToken::Increment }
                                _ => { JsToken::Plus }
                            }
                        } else { JsToken::Plus }
                    },
                    '-' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '=' => { js_iterator.next(); JsToken::CompoundAssignMinus }
                                '-' => { js_iterator.next(); JsToken::Decrement }
                                _ => { JsToken::Minus }
                            }
                        } else { JsToken::Minus }
                    },
                    '*' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '=' => { js_iterator.next(); JsToken::CompoundAssignTimes }
                                _ => { JsToken::Star }
                            }
                        } else { JsToken::Star }
                    },
                    '|' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '|' => {
                                    js_iterator.next();
                                    if js_iterator.has_next() {
                                        match js_iterator.peek().unwrap() {
                                            '=' => { js_iterator.next(); JsToken::CompoundAssignLogicalOr },
                                            _ => { JsToken::LogicalOr }
                                        }
                                    } else { JsToken::LogicalOr }
                                },
                                '=' => { js_iterator.next(); JsToken::CompoundAssignBitWiseOr }
                                _ => { JsToken::BitWiseOr }
                            }
                        } else { JsToken::BitWiseOr }
                    },
                    '&' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '&' => {
                                    js_iterator.next();
                                    if js_iterator.has_next() {
                                        match js_iterator.peek().unwrap() {
                                            '=' => { js_iterator.next(); JsToken::CompoundAssignLogicalAnd },
                                            _ => { JsToken::LogicalAnd }
                                        }
                                    } else { JsToken::LogicalAnd }
                                },
                                '=' => { js_iterator.next(); JsToken::CompoundAssignBitWiseAnd }
                                _ => { JsToken::BitWiseAnd }
                            }
                        } else { JsToken::BitWiseAnd }
                    },
                    '=' => {
                        if js_iterator.has_next() {
                            match js_iterator.peek().unwrap() {
                                '>' => { js_iterator.next(); JsToken::Arrow }
                                '=' => {
                                    js_iterator.next();
                                    if js_iterator.has_next() {
                                        match js_iterator.peek().unwrap() {
                                            '=' => { js_iterator.next(); JsToken::EqualsStrict },
                                            _ => { JsToken::Equals },
                                        }
                                    } else {
                                        JsToken::Equals
                                    }
                                }
                                _ => { JsToken::Assign }
                            }
                        } else { JsToken::Assign }
                    },

                    _ => {
                        //TODO: when we are confident we have all relevant characters, we should just ignore here (don't give an error, maybe a warning in devconsole)
                        todo!("unrecognized character in the js tokenizer: {:?}", next_char);
                    }
                };

                let token = JsTokenWithLocation { token, line, character, had_newline_before: js_iterator.new_line_pending };
                js_iterator.new_line_pending = false;
                tokens.push(token);
            }
        }
    }

    return tokens;
}


fn lex_number(js_iterator: &mut JsSourceIterator) -> JsTokenWithLocation {
    let token_line_pos = js_iterator.iter.current_line;
    let token_char_pos = js_iterator.iter.current_char;

    let mut number_text = String::new();

    number_text.push(js_iterator.next());

    let number_value = if number_text == "0" && js_iterator.has_next() && js_iterator.peek().unwrap() == 'x' {
        //Hexadecimal number

        number_text.clear();
        js_iterator.next();

        while js_iterator.has_next() && js_iterator.peek().unwrap().is_ascii_hexdigit() {
            number_text.push(js_iterator.next());
        }

        i64::from_str_radix(number_text.as_str(), 16).unwrap() as f64

    } else {
        //Normal number

        let mut seen_dot = number_text == ".";
        let mut seen_e = false;

        while js_iterator.has_next() {
            if js_iterator.peek().unwrap().is_numeric() {
                number_text.push(js_iterator.next());
            } else if js_iterator.peek().unwrap() == '.' {
                if seen_dot || seen_e {
                    break;
                }
                seen_dot = true;
                number_text.push(js_iterator.next());
            } else if js_iterator.peek().unwrap() == 'e' {
                if seen_e {
                    break;
                }
                seen_e = true;
                number_text.push(js_iterator.next());

                if js_iterator.peek().unwrap() == '+' || js_iterator.peek().unwrap() == '-' {
                    number_text.push(js_iterator.next());
                }
            } else {
                break;
            }
        }

        number_text.parse().unwrap()
    };

    let token = JsTokenWithLocation { token: JsToken::Number(number_value), line: token_line_pos,
                                      character: token_char_pos, had_newline_before: js_iterator.new_line_pending };
    js_iterator.new_line_pending = false;
    return token;
}


fn lex_template_literal(js_iterator: &mut JsSourceIterator) -> JsTokenWithLocation {
    let token_line_pos = js_iterator.iter.current_line;
    let token_char_pos = js_iterator.iter.current_char;

    js_iterator.in_template_literal = true;
    js_iterator.next(); //eat the opening `
    let mut raw_text = String::new();
    scan_template_literal_content(js_iterator, &mut raw_text);
    js_iterator.in_template_literal = false;

    //TODO: for now we just storing all text in the template in a literal token, eventually we'll to parse the contents
    let token = JsTokenWithLocation { token: JsToken::TemplateLiteral(raw_text), line: token_line_pos,
                                      character: token_char_pos, had_newline_before: js_iterator.new_line_pending };
    js_iterator.new_line_pending = false;
    return token;
}


fn scan_template_literal_content(js_iterator: &mut JsSourceIterator, raw_text: &mut String) {
    //here we just make sure we don't close the template too early, we don't interpret it yet
    while js_iterator.has_next() {
        let ch = js_iterator.next();
        match ch {
            '`' => { return; },
            '\\' => {
                raw_text.push(ch);
                if js_iterator.has_next() {
                    raw_text.push(js_iterator.next());
                }
            },
            '$' if js_iterator.peek() == Some('{') => {
                raw_text.push(ch);
                raw_text.push(js_iterator.next());
                scan_template_substitution(js_iterator, raw_text);
            },
            _ => { raw_text.push(ch); },
        }
    }
}


fn scan_template_substitution(js_iterator: &mut JsSourceIterator, raw_text: &mut String) {
    let mut brace_depth = 1;
    while js_iterator.has_next() {
        let ch = js_iterator.next();
        raw_text.push(ch);
        match ch {
            '{' => { brace_depth += 1; },
            '}' => {
                brace_depth -= 1;
                if brace_depth == 0 {
                    return;
                }
            },
            quote @ ('"' | '\'') => {
                while js_iterator.has_next() {
                    let string_char = js_iterator.next();
                    raw_text.push(string_char);
                    if string_char == '\\' && js_iterator.has_next() {
                        raw_text.push(js_iterator.next());
                    } else if string_char == quote {
                        break;
                    }
                }
            },
            '`' => {
                scan_template_literal_content(js_iterator, raw_text);
                raw_text.push('`');
            },
            _ => {},
        }
    }
}


fn eat_whitespace(iterator: &mut JsSourceIterator) {
    loop {
        let opt_peek = iterator.peek();
        if opt_peek.is_none() {
            return
        }
        if is_whitespace(opt_peek.unwrap()) {
            iterator.next();
        } else {
            return
        }
    }
}


fn is_valid_identifier_char(c: char) -> bool {
    return c.is_alphanumeric() || c == '_' || c == '$';
}


fn is_valid_first_char_of_identifier(c: char) -> bool {
    //the first char of an identifier cannot be a number
    return (c.is_alphanumeric() && !c.is_numeric()) || c == '_' || c == '$';
}


fn is_whitespace(c: char) -> bool {
    //Note that for js, newline is not whitespace (since it has semantics with semicolon insertion)
    return c == ' ' || c == '\t' || c == '\r';
}
