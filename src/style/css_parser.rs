use std::iter::Peekable;
use std::slice::Iter;

use crate::debug::debug_log_warn;
use crate::style::css_lexer::{CssToken, CssTokenWithLocation};
use crate::style::{
    AtRule,
    css_properties,
    CssCombinator,
    CssProperty,
    Declaration,
    PseudoElement,
    Selector,
    SelectorType,
    StyleRule,
};


#[derive(PartialEq, Clone)]
#[cfg_attr(debug_assertions, derive(Debug))]
pub enum CssParsedValue {
    String(String),
    List(Vec<CssParsedValue>),
    Function(CssParsedFunction),
    Hash(String),
    Comma, //We model this as a value, because the position of a comma matters in functions
    Block(Vec<CssParsedValue>), //This represents the contents of a grouping without a function like the inner part of calc(100% - (2 * 3px))
}


#[derive(PartialEq, Clone)]
#[cfg_attr(debug_assertions, derive(Debug))]
pub struct CssParsedFunction {
    pub name: String,
    pub arguments: Vec<CssParsedValue>,
}


#[derive(PartialEq, Clone)]
#[cfg_attr(debug_assertions, derive(Debug))]
pub struct ParsedDeclaration {
    pub property: CssProperty,
    pub value: CssParsedValue,
    pub important: bool,
}


#[cfg_attr(debug_assertions, derive(Debug))]
struct ParsedStyleRule {
    selector: Selector,
    declaration: ParsedDeclaration,
    at_rules: Option<Vec<AtRule>>,
}


pub fn parse_css(css_tokens: &Vec<CssTokenWithLocation>) -> Vec<StyleRule> {
    let mut style_rules = Vec::new();
    let mut token_iterator = css_tokens.iter().peekable();
    let mut current_at_rules = Vec::new();

    parse_statements(&mut style_rules, &mut token_iterator, &mut current_at_rules);

    let style_rules = process_shorthands(style_rules);

    let mut typed_rules = Vec::new();
    for rule in style_rules {
        for typed_decl in css_properties::type_declaration(rule.declaration) {
            typed_rules.push(StyleRule { selector: rule.selector.clone(), declaration: typed_decl, at_rules: rule.at_rules.clone() });
        }
    }

    return typed_rules;
}


pub fn parse_declaration_list(css_tokens: &Vec<CssTokenWithLocation>) -> Vec<Declaration> {
    let mut parsed_declarations = Vec::new();
    let mut token_iterator = css_tokens.iter().peekable();

    while token_iterator.peek().is_some() {
        let decl = parse_declaration(&mut token_iterator);
        if let Some(decl) = decl {
            parsed_declarations.extend(expand_shorthand(decl));
        }
    }

    let mut declarations = Vec::new();
    for parsed_declaration in parsed_declarations {
        declarations.extend(css_properties::type_declaration(parsed_declaration));
    }

    return declarations;
}


fn clone_or_none(current_at_rules: &Vec<AtRule>) -> Option<Vec<AtRule>> {
    if current_at_rules.len() == 0 {
        return None;
    }
    return Some(current_at_rules.clone());
}

fn process_shorthands(style_rules: Vec<ParsedStyleRule>) -> Vec<ParsedStyleRule> {
    let mut resolved_style_rules = Vec::new();

    for style_rule in style_rules {
        for declaration in expand_shorthand(style_rule.declaration) {
            resolved_style_rules.push(ParsedStyleRule { selector: style_rule.selector.clone(), declaration, at_rules: style_rule.at_rules.clone() });
        }
    }

    return resolved_style_rules;
}


fn expand_shorthand(declaration: ParsedDeclaration) -> Vec<ParsedDeclaration> {
    match declaration.property {
        CssProperty::Flex => {

            //TODO: in reality, this is more complicated, since some of the 3 values can be omitted, but how that is determined
            //      depends on the values (wether they are percentages or numbers etc.)

            match declaration.value {

                CssParsedValue::List(style_values) => {
                    let mut expanded = Vec::new();
                    let mut expecting_flex_grow = true;
                    let mut expecting_flex_shrink = true;
                    let mut expecting_flex_basis = true;

                    for part in style_values {
                        let property = if expecting_flex_grow {
                            expecting_flex_grow = false;
                            CssProperty::FlexGrow
                        } else if expecting_flex_shrink {
                            expecting_flex_shrink = false;
                            CssProperty::FlexShrink
                        } else if expecting_flex_basis {
                            expecting_flex_basis = false;
                            CssProperty::FlexBasis
                        } else {
                            break;
                        };

                        expanded.push(ParsedDeclaration { property, value: part, important: declaration.important });
                    }
                    return expanded;
                },
                CssParsedValue::String(single_value) => {
                    return vec![
                        ParsedDeclaration { property: CssProperty::FlexGrow, value: CssParsedValue::String(single_value), important: declaration.important },
                        ParsedDeclaration { property: CssProperty::FlexShrink, value: CssParsedValue::String("1".to_string()), important: declaration.important },
                        ParsedDeclaration { property: CssProperty::FlexBasis, value: CssParsedValue::String("0%".to_string()), important: declaration.important },
                    ]
                }
                _ => { return Vec::new(); }, //TODO: we need to log a warning when we have a good dev-console
            }
        },
        _ => {
            return vec![declaration];
        }
    }
}


fn parse_statements(style_rules: &mut Vec<ParsedStyleRule>, token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>, current_at_rules: &mut Vec<AtRule>) {
    while token_iterator.peek().is_some() {

        while token_iterator.peek().is_some() {
            match token_iterator.peek().unwrap().css_token {
                CssToken::Whitespace => token_iterator.next(),
                CssToken::CloseBrace => return,
                _ => break,
            };
        }

        parse_statement(style_rules, token_iterator, current_at_rules);
    }
}


fn parse_statement(style_rules: &mut Vec<ParsedStyleRule>, token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>, current_at_rules: &mut Vec<AtRule>) {
    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {
            CssToken::AtRule(keyword, rule) => {
                token_iterator.next();

                let rule = match at_rule_from_keyword(keyword.clone(), rule.clone()) {
                    Some(rule) => rule,
                    None => {
                        //TODO: this should log though some utility, so they end up in some dev console, and can be filtered and tagged as css-parsing errors etc
                        println!("Unknown css at-rule type: {}", keyword);
                        skip_block(token_iterator);
                        break;
                    },
                };
                current_at_rules.push(rule);

                loop {
                    if token_iterator.peek() == None {
                        break;
                    }

                    match &token_iterator.peek().unwrap().css_token {
                        CssToken::OpenBrace => {
                            token_iterator.next();
                            parse_statements(style_rules, token_iterator, current_at_rules);
                            token_iterator.next(); //consume the closing brace
                            break;
                        },
                        CssToken::Whitespace => {
                            token_iterator.next();
                        }
                        _ => {
                            break;
                        }
                    }
                }

                current_at_rules.pop();
                break;
            },
            CssToken::Whitespace => {
                token_iterator.next();
                continue;
            }
            _ => {
                let selectors = parse_selectors(token_iterator, false);
                parse_declaration_block(selectors, style_rules, token_iterator, current_at_rules);
                break;
            },
        }
    }
}


fn parse_selectors(token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>, nested: bool)-> Vec<Selector> {
    let mut selectors = Vec::new();
    let mut selector_elements = Vec::new();
    let mut next_combinator = CssCombinator::None;
    let mut next_selector_type = SelectorType::Name;
    let mut parsing_pseudoclass = false;
    let mut parsing_pseudoelement = false;
    let mut current_pseudoclasses = None;
    let mut current_pseudoelement = None;
    let mut current_selector_valid = true;
    let mut whitespace_seen = false;
    let mut nesting_selector_seen = false;


    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {
            CssToken::OpenBrace => {
                if next_combinator != CssCombinator::None || next_selector_type != SelectorType::Name {
                    //We are still pending an element for this to be a valid selector in this case, but it was not there
                    current_selector_valid = false;
                }

                if !selector_elements.is_empty() || nesting_selector_seen {
                    selector_elements.reverse();
                    if current_selector_valid {
                        selectors.push(Selector { elements: selector_elements, pseudoclasses: current_pseudoclasses, pseudoelement: current_pseudoelement });
                    }
                }

                return selectors;
            },
            CssToken::Comma => {
                token_iterator.next();

                if next_combinator != CssCombinator::None || next_selector_type != SelectorType::Name {
                    //We are still pending an element for this to be a valid selector in this case, but it was not there
                    current_selector_valid = false;
                }

                if !selector_elements.is_empty() || nesting_selector_seen {
                    selector_elements.reverse();
                    if current_selector_valid {
                        selectors.push(Selector { elements: selector_elements, pseudoclasses: current_pseudoclasses, pseudoelement: current_pseudoelement });
                    }
                    selector_elements = Vec::new();
                    current_pseudoclasses = None;
                    current_pseudoelement = None;
                }
                current_selector_valid = true;
                parsing_pseudoclass = false;
                parsing_pseudoelement = false;
                whitespace_seen = false;
                nesting_selector_seen = false;
                next_combinator = CssCombinator::None;
                next_selector_type = SelectorType::Name;
            },
            CssToken::Identifier(ident) | CssToken::Function(ident) => {
                token_iterator.next();

                if parsing_pseudoclass {
                    if current_pseudoclasses.is_none() {
                        current_pseudoclasses = Some(Vec::new());
                    }

                    current_pseudoclasses.as_mut().unwrap().push(ident.clone());
                    parsing_pseudoclass = false;
                } else if parsing_pseudoelement {
                    let elem = match ident.as_str() {
                        "before" => Some(PseudoElement::Before),
                        "after" => Some(PseudoElement::After),
                        //TODO: there are a few more valid ones, we drop the rest
                        _ => {
                            current_selector_valid = false;
                            None
                        }
                    };
                    current_pseudoelement = elem;
                    parsing_pseudoelement = false;
                } else {

                    if selector_elements.is_empty() {
                        if nested {
                            next_combinator = if next_combinator != CssCombinator::None {
                                next_combinator
                            } else if !nesting_selector_seen {
                                CssCombinator::Descendent
                            } else if whitespace_seen {
                                CssCombinator::Descendent
                            } else {
                                CssCombinator::None
                            };
                        }
                    } else {
                        if next_combinator == CssCombinator::None && whitespace_seen {
                            next_combinator = CssCombinator::Descendent;
                        }
                    }

                    selector_elements.push( (next_combinator, next_selector_type, ident.clone()) );
                    next_combinator = CssCombinator::None;
                    next_selector_type = SelectorType::Name;
                    whitespace_seen = false;
                }
            },
            CssToken::Whitespace => {
                whitespace_seen = true;
                parsing_pseudoclass = false;
                parsing_pseudoelement = false;
                token_iterator.next();
            },
            CssToken::Greater => {
                token_iterator.next();
                next_combinator = CssCombinator::Child;
            },
            CssToken::Plus => {
                token_iterator.next();
                next_combinator = CssCombinator::NextSibling;
            },
            CssToken::Tilde => {
                token_iterator.next();
                next_combinator = CssCombinator::GeneralSibling;
            },
            CssToken::And => {
                token_iterator.next();

                if !nested || !selector_elements.is_empty() || nesting_selector_seen {
                    //The nesting selector (&) can only be at the start of a nested selector
                    current_selector_valid = false;
                } else {
                    nesting_selector_seen = true;
                    whitespace_seen = false;
                }
            }
            CssToken::Colon => {
                token_iterator.next();

                if token_iterator.peek().is_some() {
                    match &token_iterator.peek().unwrap().css_token {
                        CssToken::Colon => {  //double colon should actually be a diffent token I think
                            token_iterator.next();
                            parsing_pseudoelement = true;
                            parsing_pseudoclass = false;
                        },
                        _ => {
                            parsing_pseudoclass = true;
                            parsing_pseudoelement = false;
                        }
                    }
                }
            },
            CssToken::OpenParenthesis => {
                token_iterator.next();

                //this is for functions in pseudoclasses

                let mut open_paren = 1;
                while token_iterator.peek().is_some() {
                    match &token_iterator.peek().unwrap().css_token {
                        CssToken::OpenParenthesis => {
                            token_iterator.next();
                            open_paren += 1;
                        },
                        CssToken::CloseParenthesis => {
                            token_iterator.next();
                            open_paren -=1 ;
                            if open_paren == 0 {
                                break;
                            }
                        },
                        _ => {
                            //TODO: eventually we will need to do something with the arguments
                            token_iterator.next();
                        }
                    }
                }
            },
            CssToken::Dot => {
                token_iterator.next();
                next_selector_type = SelectorType::Class;
            },
            CssToken::Hash => {
                token_iterator.next();
                next_selector_type = SelectorType::Id;
            },
            _ => {
                todo!(); //TODO: this should be an error
            }
        }
    }

    return selectors;
}


fn combine_nested_selector(parent: &Selector, relative: &Selector) -> Selector {
    let mut elements = relative.elements.clone();
    elements.extend(parent.elements.iter().cloned());

    //TODO: this loses which element each pseudoclass belongs to, which needs fixing once pseudoclasses are used in matching
    let pseudoclasses = match (&parent.pseudoclasses, &relative.pseudoclasses) {
        (None, None) => None,
        (parent_pseudoclasses, relative_pseudoclasses) => {
            let mut all_pseudoclasses = parent_pseudoclasses.clone().unwrap_or_default();
            all_pseudoclasses.extend(relative_pseudoclasses.iter().flatten().cloned());
            Some(all_pseudoclasses)
        }
    };

    return Selector { elements, pseudoclasses, pseudoelement: relative.pseudoelement.clone() };
}


fn parse_declaration_block(selectors: Vec<Selector>, style_rules: &mut Vec<ParsedStyleRule>, token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>,
                           current_at_rules: &mut Vec<AtRule>) {
    while token_iterator.peek().is_some() {
        match token_iterator.peek().unwrap().css_token {
            CssToken::OpenBrace => {
                token_iterator.next();
                break;
            },
            _ => {
                todo!(); //TODO: this should be an error
            }
        }
    }

    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {
            CssToken::CloseBrace => {
                token_iterator.next();
                return
            },
            CssToken::Whitespace => {
                token_iterator.next();
            },
            CssToken::AtRule(keyword, prelude) => {
                token_iterator.next();

                let has_block = token_iterator.peek().is_some_and(|token| token.css_token == CssToken::OpenBrace);
                match at_rule_from_keyword(keyword.clone(), prelude.clone()) {
                    Some(rule @ (AtRule::Media(_) | AtRule::Supports(_) | AtRule::Container(_))) if has_block => {
                        current_at_rules.push(rule);
                        parse_declaration_block(selectors.clone(), style_rules, token_iterator, current_at_rules);
                        current_at_rules.pop();
                    },
                    _ => {
                        skip_block(token_iterator);
                    }
                }
            },
            _ => {
                let mut lookahead = token_iterator.clone();
                let mut paren_depth: u32 = 0;
                let mut is_nested_rule = false;
                while let Some(token) = lookahead.next() {
                    match token.css_token {
                        CssToken::OpenParenthesis => paren_depth += 1,
                        CssToken::CloseParenthesis => paren_depth = paren_depth.saturating_sub(1),
                        CssToken::OpenBrace if paren_depth == 0 => {
                            //if we have a brace outside any function, we have a rule, not a declaration
                            is_nested_rule = true;
                            break;
                        },
                        CssToken::Semicolon | CssToken::CloseBrace if paren_depth == 0 => break,
                        _ => {},
                    }
                }

                if is_nested_rule {

                    let nested_selectors = parse_selectors(token_iterator, true);
                    let mut combined = Vec::new();
                    for parent in &selectors {
                        for child in &nested_selectors {
                            combined.push(combine_nested_selector(parent, child));
                        }
                    }
                    parse_declaration_block(combined, style_rules, token_iterator, current_at_rules);

                } else {
                    let declaration = parse_declaration(token_iterator);
                    if declaration.is_some() {
                        for selector in &selectors {
                            let new_decl = declaration.as_ref().unwrap().clone();
                            style_rules.push(ParsedStyleRule { selector: selector.clone(), declaration: new_decl, at_rules: clone_or_none(current_at_rules) });
                        }
                    }
                }
            }
        }
    }
}


fn parse_declaration(token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>) -> Option<ParsedDeclaration> {
    let mut parsed_property = None;
    let mut parsed_value = None;
    let mut important = false;

    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {

            CssToken::Identifier(ident) => {
                if parsed_property.is_none() {
                    token_iterator.next();

                    parsed_property = CssProperty::from_string(&ident);
                    if parsed_property.is_none() {
                        debug_log_warn(format!("Unknown css property: {}", ident));
                        skip_to_end_of_declaration(token_iterator);
                    }
                } else if parsed_value.is_none() {
                    match parse_value(token_iterator) {
                        Some(value) => parsed_value = Some(value),
                        None => {
                            skip_to_end_of_declaration(token_iterator);
                            return None;
                        }
                    }
                } else {
                    todo!(); //TODO: this should be an error (we should have returned already if both are filled)
                }
            },
            CssToken::Semicolon => {
                token_iterator.next();
                if parsed_property.is_some() && parsed_value.is_some() {
                    return Some(ParsedDeclaration { property: parsed_property.unwrap(), value: parsed_value.unwrap(), important });
                }
                return None;
            },
            CssToken::CloseBrace => {
                if parsed_property.is_some() && parsed_value.is_some() {
                    return Some(ParsedDeclaration { property: parsed_property.unwrap(), value: parsed_value.unwrap(), important });
                }
                return None;
            },
            CssToken::ExclamationMark => {
                token_iterator.next();

                while token_iterator.peek().is_some() {
                    match &token_iterator.peek().unwrap().css_token {
                        CssToken::Identifier(ident) => {
                            if ident.to_ascii_lowercase() == "important" {
                                token_iterator.next();
                                important = true;
                                break;
                            } else {
                                todo!(); //TODO: some kind of error
                            }
                        },
                        CssToken::Whitespace => {
                            token_iterator.next();
                        },
                        _ => {
                            todo!(); //TODO: some kind of errors
                        }
                    }
                }
            },
            CssToken::Colon => {
                token_iterator.next();
                if parsed_property.is_none() || parsed_value.is_some() {
                    todo!() //TODO: this should be an error
                }
            },
            CssToken::Whitespace => {
                token_iterator.next();
            },
            CssToken::Hash | CssToken::Function(_) => {
                if parsed_property.is_some() && parsed_value.is_none() {
                    match parse_value(token_iterator) {
                        Some(value) => parsed_value = Some(value),
                        None => {
                            skip_to_end_of_declaration(token_iterator);
                            return None;
                        }
                    }
                } else {
                    todo!(); //TODO: this should be an error
                }
            }
            _ => {
                todo!(); //TODO: this should be an error
            }
        }
    }

    if parsed_property.is_some() && parsed_value.is_some() {
        return Some(ParsedDeclaration { property: parsed_property.unwrap(), value: parsed_value.unwrap(), important });
    }
    return None;
}


fn at_rule_from_keyword(keyword: String, prelude: String) -> Option<AtRule> {
    return match keyword.as_str() {
        "container" => Some(AtRule::Container(prelude)),
        "media" => Some(AtRule::Media(prelude)),
        "supports" => Some(AtRule::Supports(prelude)),
        "keyframes" => Some(AtRule::Keyframes(prelude)),
        _ => None,
    };
}


fn skip_to_end_of_declaration(token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>) {
    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {
            CssToken::Semicolon => {
                token_iterator.next();
                return;
            },
            CssToken::CloseBrace => {
                return;
            }
            _ => {
                token_iterator.next();
            },
        }
    }
}


fn skip_block(token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>) {
    if token_iterator.peek().is_none() || token_iterator.peek().unwrap().css_token != CssToken::OpenBrace {
        return;
    }

    let mut open_braces = 0;
    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {
            CssToken::OpenBrace => {
                token_iterator.next();
                open_braces += 1;
            },
            CssToken::CloseBrace => {
                token_iterator.next();
                open_braces -= 1;
                if open_braces == 0 {
                    return;
                }
            },
            _ => { token_iterator.next(); }
        }
    }
}


fn parse_value(token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>) -> Option<CssParsedValue> {
    let mut elements = parse_sequence(token_iterator, false)?;
    if elements.len() == 1 {
        return Some(elements.remove(0));
    } else {
        return Some(CssParsedValue::List(elements));
    }
}


fn parse_sequence(token_iterator: &mut Peekable<Iter<CssTokenWithLocation>>, nested: bool) -> Option<Vec<CssParsedValue>> {
    let mut elements = Vec::new();

    while token_iterator.peek().is_some() {
        match &token_iterator.peek().unwrap().css_token {
            CssToken::Whitespace => {
                token_iterator.next();
            },
            CssToken::CloseBrace | CssToken::Semicolon | CssToken::ExclamationMark => {
                if nested {
                    return None;
                } else {
                    return Some(elements);
                }
            },
            CssToken::CloseParenthesis => {
                if nested {
                    token_iterator.next();
                    return Some(elements);
                } else {
                    return None;
                }
            },
            CssToken::Identifier(ident) => {
                token_iterator.next();
                elements.push(CssParsedValue::String(ident.clone()));
            },
            CssToken::Plus => {
                token_iterator.next();
                elements.push(CssParsedValue::String("+".to_string()));
            },
            CssToken::Comma => {
                token_iterator.next();
                elements.push(CssParsedValue::Comma);
            },
            CssToken::Hash => {
                token_iterator.next();
                if token_iterator.peek() != None {
                    match &token_iterator.peek().unwrap().css_token {
                        CssToken::Identifier(ident) => {
                            token_iterator.next();
                            elements.push(CssParsedValue::Hash(ident.clone()));
                        },
                        _ => { return None; }
                    }
                } else {
                    return None;
                }
            },
            CssToken::Function(function_name) => {
                token_iterator.next();
                token_iterator.next(); //consume the opening (
                let arguments = parse_sequence(token_iterator, true)?;
                elements.push(CssParsedValue::Function(CssParsedFunction { name: function_name.clone(), arguments }));
            },
            CssToken::OpenParenthesis => {
                token_iterator.next();
                let arguments = parse_sequence(token_iterator, true)?;
                elements.push(CssParsedValue::Block(arguments));
            },
            _ => {
                return None;
            },
        }
    }

    if nested {
        return None;
    }
    return Some(elements);
}
