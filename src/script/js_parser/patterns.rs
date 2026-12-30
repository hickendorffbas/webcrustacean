use std::rc::Rc;

use crate::script::js_ast::*;
use crate::script::js_parser::{
    ParseError,
    ParseErrorType,
    ParseResult,
    ParserState,
    expect,
    keyword_token_as_property_name,
    pratt_parse_expression,
};
use crate::script::js_parser::js_lexer::{JsToken, JsTokenWithLocation};


pub(super) fn parse_binding_pattern(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstAssignmentPattern> {
    match &tokens[parser_state.cursor].token {
        JsToken::Identifier(name) => {
            parser_state.next();
            return ParseResult::Ok(JsAstAssignmentPattern::Target(Rc::from(JsAstExpression::Identifier(JsAstIdentifier { name: name.clone() }))));
        },
        JsToken::OpenBrace => {
            return parse_object_binding_pattern(tokens, parser_state);
        },
        JsToken::OpenBracket => {
            return parse_array_binding_pattern(tokens, parser_state);
        },
        _ => {
            return ParseResult::Err(ParseError::error_for_token(ParseErrorType::IdentierExpected, tokens, parser_state));
        },
    }
}


fn parse_object_binding_pattern(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstAssignmentPattern> {
    expect(tokens, parser_state, JsToken::OpenBrace)?;

    let mut properties = Vec::new();
    let mut rest = None;

    loop {
        let (property_name, shorthand_allowed) = match &tokens[parser_state.cursor].token {
            JsToken::CloseBrace => {
                parser_state.next();
                break;
            },
            JsToken::Ellipsis => {
                parser_state.next();
                match &tokens[parser_state.cursor].token {
                    JsToken::Identifier(ident) => {
                        parser_state.next();
                        rest = Some(JsAstIdentifier { name: ident.clone() });
                        expect(tokens, parser_state, JsToken::CloseBrace)?;  //the rest operator must be the last in the list
                        break;
                    },
                    _ => {
                        todo!(); //TODO: some kind of error
                    },
                }
            },
            JsToken::Identifier(name) => (name.clone(), true),
            JsToken::LiteralString(literal) => (literal.clone(), false),
            token => {
                match keyword_token_as_property_name(token) {
                    Some(keyword_name) => (keyword_name, false),
                    None => todo!(), //TODO: some kind of error
                }
            }
        };
        parser_state.next(); //consume the key

        let target = match &tokens[parser_state.cursor].token {
            JsToken::Colon => {
                parser_state.next();

                match &tokens[parser_state.cursor].token {
                    JsToken::Identifier(ident) => {
                        parser_state.next();
                        JsAstIdentifier { name: ident.clone() }
                    },
                    _ => {
                        todo!(); //TODO: some kind of error
                    }
                }

            },
            _ => {
                if shorthand_allowed {
                    JsAstIdentifier { name: property_name.clone() }
                } else {
                    todo!(); //TODO: some kind of error
                }
            },
        };

        let default = match &tokens[parser_state.cursor].token {
            JsToken::Assign => {
                parser_state.next();
                Some(Rc::from(pratt_parse_expression(tokens, parser_state, 0, true)?))
            },
            _ => None,
        };

        properties.push(JsAstObjectPatternProperty { property_name, target, default });

        match &tokens[parser_state.cursor].token {
            JsToken::Comma => {
                parser_state.next();
                continue;
            },
            JsToken::CloseBrace => {
                parser_state.next();
                break;
            },
            _ => {
                todo!(); //TODO: some kind of error
            }
        }
    }

    return ParseResult::Ok(JsAstAssignmentPattern::Object { properties, rest })
}


fn parse_array_binding_pattern(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstAssignmentPattern> {
    expect(tokens, parser_state, JsToken::OpenBracket)?;

    let mut elements = Vec::new();

    loop {
        let name = match &tokens[parser_state.cursor].token {
            JsToken::CloseBracket => {
                parser_state.next();
                break;
            },
            JsToken::Comma => {
                parser_state.next();
                elements.push(None);
                continue;
            }
            JsToken::Identifier(name) => name.clone(),
            _ => {
                todo!(); //TODO: some kind of error
            }
        };
        parser_state.next();

        elements.push(Some(JsAstIdentifier { name }));

        match &tokens[parser_state.cursor].token {
            JsToken::Comma => {
                parser_state.next();
                continue;
            },
            JsToken::CloseBracket => {
                parser_state.next();
                break;
            },
            _ => {
                todo!(); //TODO: some kind of error
            }
        }
    }

    return ParseResult::Ok(JsAstAssignmentPattern::Array(elements));
}


pub(super) fn pattern_as_identifier(pattern: &JsAstAssignmentPattern) -> Option<JsAstIdentifier> {
    return match pattern {
        JsAstAssignmentPattern::Target(target) => {
            match target.as_ref() {
                JsAstExpression::Identifier(ident) => {
                    Some(ident.clone())
                },
                _ => None,
            }
        },
        _ => None,
    }
}


pub(super) fn expression_to_assignment_pattern(tokens: &Vec<JsTokenWithLocation>, parser_state: &ParserState,
                                               expression: JsAstExpression) -> ParseResult<JsAstAssignmentPattern> {

    return match expression {
        JsAstExpression::ArrayLiteral(literal) => {
            let mut targets = Vec::new();

            for item in literal.elements {
                match item {
                    JsAstArrayLiteralMember::Normal(js_ast_expression) => {
                        match js_ast_expression {
                            JsAstExpression::Identifier(target) => {
                                targets.push(Some(target));
                            },
                            _ => {
                                todo!(); //TODO: some kind of error
                            }
                        }
                    },
                    JsAstArrayLiteralMember::Spread(_) => {
                        todo!(); //TODO: implement
                    },
                    JsAstArrayLiteralMember::Hole => {
                        targets.push(None);
                    }
                }
            }
            ParseResult::Ok(JsAstAssignmentPattern::Array(targets))
        }
        JsAstExpression::ObjectLiteral(literal) => {
            let mut properties = Vec::new();
            let mut rest = None;

            for member in literal.members {
                if rest.is_some() {
                    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::RestElementMustBeLast, tokens, parser_state));
                }

                match member {
                    JsAstObjectLiteralMember::Property(JsAstExpression::StringLiteral(property_name), JsAstExpression::Identifier(target)) => {
                        properties.push(JsAstObjectPatternProperty { property_name, target, default: None });
                    },
                    JsAstObjectLiteralMember::Property(JsAstExpression::StringLiteral(property_name), JsAstExpression::Assignment(assignment)) => {
                        //This means its a destructuring with a default value
                        match assignment.left {
                            JsAstAssignmentPattern::Target(target_ast) => {
                                match target_ast.as_ref() {
                                    JsAstExpression::Identifier(target) => {
                                        properties.push(JsAstObjectPatternProperty { property_name, target: target.clone(), default: Some(assignment.right) });
                                    },
                                    _ => todo!(), //TODO: should this be an error?
                                }
                            },
                            _ => todo!(), //TODO: should this be an error?
                        }
                    },
                    JsAstObjectLiteralMember::Spread(JsAstExpression::Identifier(target)) => {
                        rest = Some(target);
                    },
                    _ => {
                        todo!(); //TODO: some kind of error
                    }
                }
            }
            ParseResult::Ok(JsAstAssignmentPattern::Object { properties, rest })
        },
        _ => {
            ParseResult::Ok(JsAstAssignmentPattern::Target(Rc::from(expression)))
        },
    };
}

