use std::mem;
use std::rc::Rc;

use crate::network::url::Url;
use crate::script::js_ast::*;
use crate::script::js_console;
use crate::script::js_lexer::{JsToken, JsTokenWithLocation};


struct ParserState {
    cursor: usize,  //cursor points at the next token to read
    number_of_tokens: usize,
    source_url: Url,
    in_is_allowed: bool,
}
impl ParserState {
    fn has_ended(&self) -> bool {
        return self.cursor >= self.number_of_tokens;
    }
    fn next(&mut self) {
        self.cursor += 1;
    }
}


pub type ParseResult<T> = Result<T, ParseError>;
pub struct ParseError {
    error_type: ParseErrorType,
    line: u32,
    character: u32,
    url: Url,
}
#[derive(PartialEq)]
pub enum ParseErrorType {
    EOF,
    IdentierExpected,
    ExpectedEndOfArgumentList,
    UnexpectedToken,
    MissingInitializerInConst,
}
impl ParseError {
    fn error_message(&self) -> String {
        match self.error_type {
            ParseErrorType::EOF => format!("Unexpected end of script at {}:{} ({})", self.line, self.character, self.url.to_string()),
            ParseErrorType::IdentierExpected => format!("Identifier expected at {}:{} ({})", self.line, self.character, self.url.to_string()),
            ParseErrorType::ExpectedEndOfArgumentList => format!("Expected end of argument list at {}:{} ({})", self.line, self.character, self.url.to_string()),
            ParseErrorType::UnexpectedToken => format!("Unexpected character at {}:{} ({})", self.line, self.character, self.url.to_string()),
            ParseErrorType::MissingInitializerInConst => format!("Missing initializer in const declaration at {}:{} ({})", self.line, self.character, self.url.to_string()),
        }
    }
    fn error_for_token(error_type: ParseErrorType, tokens: &Vec<JsTokenWithLocation>, parser_state: &ParserState) -> ParseError {
        let points_at_previous_token = matches!(error_type, ParseErrorType::EOF | ParseErrorType::MissingInitializerInConst);
        let (line, character) = if points_at_previous_token {
            (tokens[parser_state.cursor - 1].line, tokens[parser_state.cursor - 1].character)
        } else {
            (tokens[parser_state.cursor].line, tokens[parser_state.cursor].character)
        };
        return ParseError { error_type, line, character, url: parser_state.source_url.clone() }
    }
}


pub fn parse_js(tokens: &Vec<JsTokenWithLocation>, source_url: &Url) -> Script {
    let mut parser_state = ParserState { cursor: 0, number_of_tokens: tokens.len(), source_url: source_url.clone(), in_is_allowed: true };
    let mut statements = Vec::new();

    while !parser_state.has_ended() {
        let possible_statement = parse_statement(tokens, &mut parser_state);
        match possible_statement {
            ParseResult::Ok(node) => {
                if node.is_some() {
                    statements.push(node.unwrap())
                }
            }
            ParseResult::Err(error) => {
                js_console::log_js_error(&error.error_message());
                return Vec::new();
            }
        }
    }

    return statements;
}


fn expect(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState, expected_token: JsToken) -> ParseResult<()> {
    if parser_state.has_ended() {
        return ParseResult::Err(ParseError::error_for_token(ParseErrorType::EOF, tokens, parser_state));
    }

    let next_token = &tokens[parser_state.cursor].token;

    if mem::discriminant(next_token) == mem::discriminant(&expected_token) {
        parser_state.next();
        return ParseResult::Ok(());
    } else {
        return ParseResult::Err(ParseError::error_for_token(ParseErrorType::UnexpectedToken, tokens, parser_state));
    }
}


fn expect_statement_terminator(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<()> {
    if parser_state.has_ended() {
        return ParseResult::Ok(());
    }

    let next_token = &tokens[parser_state.cursor];

    match next_token.token {
        JsToken::Semicolon => {
            parser_state.next();
            return ParseResult::Ok(());
        },
        JsToken::CloseBrace => {
            //we don't consume the '}', because the block parser needs it, but we consider the statement terminated
            return ParseResult::Ok(());
        },
        _ => {},
    }

    if next_token.had_newline_before {
        //a semicolon is inserted before this token
        return ParseResult::Ok(());
    }

    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::UnexpectedToken, tokens, parser_state));
}


fn parse_statement(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<Option<JsAstStatement>> {

    if parser_state.has_ended() {
        return ParseResult::Ok(None);
    }

    match &tokens[parser_state.cursor].token {
        JsToken::KeyWordFunction => {
            parser_state.next();
            let ast = parse_function_declaration(tokens, parser_state)?;
            return Ok(Some(JsAstStatement::FunctionDeclaration(ast)));
        },
        JsToken::KeyWordReturn => {
            parser_state.next();

            match &tokens[parser_state.cursor].token {
                JsToken::Semicolon | JsToken::CloseBrace => {
                    expect_statement_terminator(tokens, parser_state)?;
                    return ParseResult::Ok(Some(JsAstStatement::Return(None)));
                },
                _ => {},
            }

            let ast = pratt_parse_expression(tokens, parser_state, 0, false)?;
            expect_statement_terminator(tokens, parser_state)?;
            return ParseResult::Ok(Some(JsAstStatement::Return(Some(ast))));
        },
        JsToken::KeyWordIf => {
            parser_state.next();
            let ast = parse_conditional(tokens, parser_state)?;
            return Ok(Some(ast));
        },
        JsToken::KeyWordWhile => {
            parser_state.next();
            let ast = parse_while_loop(tokens, parser_state)?;
            return Ok(Some(ast));
        },
        JsToken::KeyWordFor => {
            parser_state.next();
            let ast = parse_for_loop(tokens, parser_state)?;
            return Ok(Some(ast));
        },
        JsToken::KeyWordTry => {
            parser_state.next();
            let ast = parse_try_catch(tokens, parser_state)?;
            return Ok(Some(ast));
        },
        JsToken::KeyWordThrow => {
            parser_state.next();
            let ast = pratt_parse_expression(tokens, parser_state, 0, false)?;
            expect_statement_terminator(tokens, parser_state)?;
            return ParseResult::Ok(Some(JsAstStatement::Throw(JsAstThrow { expression: Rc::from(ast) })));
        },
        decl_keyword @ (JsToken::KeyWordVar | JsToken::KeyWordLet | JsToken::KeyWordConst) => {
            parser_state.next();

            let decl_type = match decl_keyword {
                JsToken::KeyWordVar => { DeclType::Var },
                JsToken::KeyWordLet => { DeclType::Let },
                JsToken::KeyWordConst => { DeclType::Const },
                _ => { unreachable!(); }
            };

            let ast = parse_declaration(tokens, parser_state, decl_type)?;
            let result = ParseResult::Ok(Some(JsAstStatement::Declaration(ast)));

            expect_statement_terminator(tokens, parser_state)?;
            return result;
        },
        JsToken::Semicolon => {
            parser_state.next();
            return ParseResult::Ok(None);
        }
        _ => {},
    }

    let expression_result = pratt_parse_expression(tokens, parser_state, 0, false)?;
    expect_statement_terminator(tokens, parser_state)?;
    return ParseResult::Ok(Some(JsAstStatement::Expression(expression_result)));
}


fn pratt_parse_expression(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState, min_binding_power: u8,
                          needs_assignment_expression: bool) -> ParseResult<JsAstExpression> {

    let mut lhs = parse_expression_prefix(tokens, parser_state)?;

    loop {
        if parser_state.has_ended() {
            break;
        };

        match &tokens[parser_state.cursor].token {
            JsToken::Comma => {
                if needs_assignment_expression {
                    //we can pop back to the previous level of parsing
                    break;
                }
            },

            //postfix operator parsing:
            JsToken::OpenBracket => {
                parser_state.next();

                let index_expression = pratt_parse_expression(tokens, parser_state, min_binding_power, true)?;
                let index_node = JsAstExpression::BinOp(JsAstBinOp {
                        op: JsBinOp::PropertyAccess, left: Rc::from(lhs), right: Rc::from(index_expression), is_dot_property_access: false
                });

                expect(tokens, parser_state, JsToken::CloseBracket)?;

                lhs = index_node;
                continue;
            }

            _ => {},
        }


        let current_token = &tokens[parser_state.cursor];

        if (current_token.token == JsToken::Increment || current_token.token == JsToken::Decrement) && current_token.had_newline_before {
            //If we had a newline before encountering these, they should be prefix, not postfix, so we break the expression here
            break;
        }

        let powers = infix_binding_power(&current_token.token);
        if powers.is_none() {
            //No operator was recognized, expression is done
            break;
        }
        let (left_bp, right_bp) = powers.unwrap();


        if left_bp < min_binding_power {
            break;
        }

        match &tokens[parser_state.cursor].token {

            JsToken::Dot => {
                parser_state.next();

                if let Some(keyword) = keyword_token_as_property_name(&tokens[parser_state.cursor].token) {
                    parser_state.next();
                    lhs = JsAstExpression::BinOp(JsAstBinOp { op: JsBinOp::PropertyAccess, left: Rc::from(lhs),
                                                            right: Rc::from(JsAstExpression::Identifier(JsAstIdentifier { name: keyword })),
                                                            is_dot_property_access: true });
                } else {
                    match &tokens[parser_state.cursor].token {
                        JsToken::Identifier(ident) => {
                            parser_state.next();
                            lhs = JsAstExpression::BinOp(JsAstBinOp { op: JsBinOp::PropertyAccess, left: Rc::from(lhs),
                                                                    right: Rc::from(JsAstExpression::Identifier(JsAstIdentifier { name: ident.clone() })),
                                                                    is_dot_property_access: true });
                        },
                        _ => {
                            return ParseResult::Err(ParseError::error_for_token(ParseErrorType::IdentierExpected, tokens, parser_state));
                        }
                    }
                }
            },

            JsToken::Assign => {
                parser_state.next();

                let assign_left = convert_left_side_of_assign(lhs); //TODO: this will convert destructuring patterns, but that might not be allowed here
                                                                    //      but instead only in declaration (where we now already support it)

                let rhs = pratt_parse_expression(tokens, parser_state, right_bp, true)?;
                lhs = JsAstExpression::Assignment(JsAstAssign { left: assign_left, right: Rc::from(rhs) });
            },

            compound @ (JsToken::CompoundAssignAdd | JsToken::CompoundAssignMinus | JsToken::CompoundAssignTimes | JsToken::CompoundAssignDiv |
                        JsToken::CompoundAssignBitWiseOr | JsToken::CompoundAssignBitWiseXor | JsToken::CompoundAssignBitWiseAnd) => {
                parser_state.next();

                let rhs = pratt_parse_expression(tokens, parser_state, right_bp, true)?;

                let op = match compound {
                    JsToken::CompoundAssignAdd        => JsBinOp::Plus,
                    JsToken::CompoundAssignMinus      => JsBinOp::Minus,
                    JsToken::CompoundAssignTimes      => JsBinOp::Times,
                    JsToken::CompoundAssignDiv        => JsBinOp::Divide,
                    JsToken::CompoundAssignBitWiseOr  => JsBinOp::BitWiseOr,
                    JsToken::CompoundAssignBitWiseXor => JsBinOp::BitWiseXor,
                    JsToken::CompoundAssignBitWiseAnd => JsBinOp::BitWiseAnd,
                    _ => panic!("This should never happen"),
                };

                let lhs_rc = Rc::from(lhs);
                let rhs = JsAstExpression::BinOp(JsAstBinOp { op, left: lhs_rc.clone(), right: Rc::from(rhs), is_dot_property_access: false });
                lhs = JsAstExpression::Assignment(JsAstAssign { left: JsAstAssignmentPattern::Target(lhs_rc), right: Rc::from(rhs) });
            },

            binop @ (JsToken::Plus | JsToken::Minus | JsToken::Star | JsToken::ForwardSlash | JsToken::LeftShift | JsToken::RightShift | JsToken::BitWiseXor |
                     JsToken::Equals | JsToken::EqualsStrict | JsToken::LogicalAnd | JsToken::LogicalOr | JsToken::BitWiseOr | JsToken::BitWiseAnd | JsToken::Comma |
                     JsToken::Bigger | JsToken::Smaller | JsToken::KeyWordIn | JsToken::Remainder | JsToken::BiggerOrEqual | JsToken::SmallerOrEqual |
                     JsToken::UnsignedRightShift | JsToken::NotEquals | JsToken::NotEqualsStrict | JsToken::NullishCoalescing) => {

                if matches!(binop, JsToken::KeyWordIn) && !parser_state.in_is_allowed {
                    //There is situations where "in" is not allowed, for example on the left size of for(.... in ....)
                    return ParseResult::Ok(lhs);
                }

                parser_state.next();

                let rhs = pratt_parse_expression(tokens, parser_state, right_bp, true)?;

                let js_binop = match binop {
                    JsToken::Plus               => JsBinOp::Plus,
                    JsToken::Minus              => JsBinOp::Minus,
                    JsToken::Star               => JsBinOp::Times,
                    JsToken::ForwardSlash       => JsBinOp::Divide,
                    JsToken::Equals             => JsBinOp::Equals,
                    JsToken::EqualsStrict       => JsBinOp::EqualsStrict,
                    JsToken::NotEquals          => JsBinOp::NotEquals,
                    JsToken::NotEqualsStrict    => JsBinOp::NotEqualsStrict,
                    JsToken::LogicalAnd         => JsBinOp::LogicalAnd,
                    JsToken::LogicalOr          => JsBinOp::LogicalOr,
                    JsToken::BitWiseOr          => JsBinOp::BitWiseOr,
                    JsToken::BitWiseXor         => JsBinOp::BitWiseXor,
                    JsToken::BitWiseAnd         => JsBinOp::BitWiseAnd,
                    JsToken::Comma              => JsBinOp::Comma,
                    JsToken::LeftShift          => JsBinOp::LeftShift,
                    JsToken::RightShift         => JsBinOp::RightShift,
                    JsToken::Bigger             => JsBinOp::Bigger,
                    JsToken::Smaller            => JsBinOp::Smaller,
                    JsToken::BiggerOrEqual      => JsBinOp::BiggerOrEqual,
                    JsToken::SmallerOrEqual     => JsBinOp::SmallerOrEqual,
                    JsToken::KeyWordIn          => JsBinOp::In,
                    JsToken::Remainder          => JsBinOp::Remainder,
                    JsToken::UnsignedRightShift => JsBinOp::UnsignedRightShift,
                    JsToken::NullishCoalescing  => JsBinOp::NullishCoalescing,
                    _ => panic!("This should never happen"),
                };

                lhs = JsAstExpression::BinOp(JsAstBinOp { op: js_binop, left: Rc::from(lhs), right: Rc::from(rhs), is_dot_property_access: false });
            },

            JsToken::OpenParenthesis => {
                parser_state.next();

                let arguments = parse_list_of_arguments(tokens, parser_state)?;
                lhs = JsAstExpression::FunctionCall(JsAstFunctionCall { function_expression: Rc::from(lhs), arguments });
            },

            JsToken::TemplateLiteral(template_literal) => { //this is a tagged template (since it is a postfix)
                parser_state.next();

                //TODO: we should call the function with the right data, after we implemented evaluating the ${} parts in the template
                //      for now we just pretend it has no placeholders, and pass everthing as 1 string.
                let elements = vec![JsAstArrayLiteralMember::Normal(JsAstExpression::StringLiteral(template_literal.clone()))];
                let strings = JsAstExpression::ArrayLiteral(JsAstArrayLiteral { elements });
                let args = vec![JsAstFunctionCallArgument::Normal(strings)];
                lhs = JsAstExpression::FunctionCall(JsAstFunctionCall { function_expression: Rc::from(lhs), arguments: args });
            },

            JsToken::QuestionMark => {
                parser_state.next();

                let if_true_expression = pratt_parse_expression(tokens, parser_state, right_bp, true)?;
                expect(tokens, parser_state, JsToken::Colon)?;
                let if_false_expression = pratt_parse_expression(tokens, parser_state, right_bp, true)?;

                lhs = JsAstExpression::Ternary(JsAstTernary { condition: Rc::from(lhs), if_true: Rc::from(if_true_expression), if_false: Rc::from(if_false_expression) });
            },

            JsToken::Increment => {
                parser_state.next();
                lhs = JsAstExpression::UnaryOp(JsAstUnOp { op: JsUnOp::PostfixIncrement, operand: Rc::from(lhs) });
            },
            JsToken::Decrement => {
                parser_state.next();
                lhs = JsAstExpression::UnaryOp(JsAstUnOp { op: JsUnOp::PostfixDecrement, operand: Rc::from(lhs) });
            },

            JsToken::Arrow => {
                parser_state.next();

                let parameters = convert_left_side_of_arrow(tokens, parser_state, &lhs)?;
                lhs = parse_arrow_function_body(tokens, parser_state, parameters, right_bp)?;
            },

            JsToken::OptionalChainer => {
                //We now need to process the rest of the chain here, since the ?. is short circuiting. We need to make sure all of it
                //end up under the same node, so the right parts can be skipped.
                let mut links = Vec::new();

                loop {
                    if parser_state.has_ended() {
                        break;
                    }

                    let optional = tokens[parser_state.cursor].token == JsToken::OptionalChainer;
                    if optional {
                        parser_state.next();
                        if parser_state.has_ended() {
                            return ParseResult::Err(ParseError::error_for_token(ParseErrorType::EOF, tokens, parser_state));
                        }

                        if let Some(keyword) = keyword_token_as_property_name(&tokens[parser_state.cursor].token) {
                            parser_state.next();
                            links.push(JsAstChainLink { optional: true, kind: JsAstChainLinkKind::Property(JsAstExpression::StringLiteral(keyword)) });
                            continue;
                        }
                    }

                    match &tokens[parser_state.cursor].token {
                        JsToken::Dot if !optional => {
                            parser_state.next();

                            if let Some(keyword) = keyword_token_as_property_name(&tokens[parser_state.cursor].token) {
                                parser_state.next();
                                links.push(JsAstChainLink { optional: false, kind: JsAstChainLinkKind::Property(JsAstExpression::StringLiteral(keyword)) });
                            } else {
                                match &tokens[parser_state.cursor].token {
                                    JsToken::Identifier(ident) => {
                                        parser_state.next();
                                        links.push(JsAstChainLink { optional: false, kind: JsAstChainLinkKind::Property(JsAstExpression::StringLiteral(ident.clone())) });
                                    },
                                    _ => {
                                        return ParseResult::Err(ParseError::error_for_token(ParseErrorType::IdentierExpected, tokens, parser_state));
                                    }
                                }
                            }
                        },
                        JsToken::Identifier(ident) if optional => {
                            parser_state.next();
                            links.push(JsAstChainLink { optional: true, kind: JsAstChainLinkKind::Property(JsAstExpression::StringLiteral(ident.clone())) });
                        },
                        JsToken::OpenBracket => {
                            parser_state.next();
                            let index_expression = pratt_parse_expression(tokens, parser_state, 0, false)?;
                            expect(tokens, parser_state, JsToken::CloseBracket)?;
                            links.push(JsAstChainLink { optional, kind: JsAstChainLinkKind::Property(index_expression) });
                        },
                        JsToken::OpenParenthesis => {
                            parser_state.next();
                            let arguments = parse_list_of_arguments(tokens, parser_state)?;
                            links.push(JsAstChainLink { optional, kind: JsAstChainLinkKind::Call(arguments) });
                        },
                        _ if optional => {
                            return ParseResult::Err(ParseError::error_for_token(ParseErrorType::IdentierExpected, tokens, parser_state));
                        },
                        _ => break,
                    }
                }

                lhs = JsAstExpression::OptionalChain(JsAstOptionalChain { base: Rc::from(lhs), links });
            }

            _ => todo!(),
        }
    }

    return ParseResult::Ok(lhs);
}


fn parse_expression_prefix(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstExpression> {

    if parser_state.has_ended() {
        return ParseResult::Err(ParseError::error_for_token(ParseErrorType::EOF, tokens, parser_state));
    }

    match &tokens[parser_state.cursor].token {

        operator @ (JsToken::Minus | JsToken::Plus | JsToken::ExclamationMark | JsToken::BitWiseNot) => {
            //These are the unary operators
            parser_state.next();

            let right_bp = prefix_binding_power(operator);

            let rhs = pratt_parse_expression(tokens, parser_state, right_bp, true)?;
            let un_op = match operator {
                JsToken::Minus => JsUnOp::Minus,
                JsToken::Plus => JsUnOp::Plus,
                JsToken::ExclamationMark => JsUnOp::Not,
                JsToken::BitWiseNot => JsUnOp::BitWiseNot,
                _ => unreachable!(),
            };
            return ParseResult::Ok(JsAstExpression::UnaryOp(JsAstUnOp { op: un_op, operand: Rc::from(rhs) }))
        },

        JsToken::Number(literal_number) => {
            parser_state.next();
            return ParseResult::Ok(JsAstExpression::NumericLiteral(literal_number.clone()));
        },
        JsToken::LiteralString(literal_string) => {
            parser_state.next();
            return ParseResult::Ok(JsAstExpression::StringLiteral(literal_string.clone()));
        },
        JsToken::TemplateLiteral(template_literal) => {
            parser_state.next();
            //TODO: eventually we first need to run the code in the template before returning the string, this needs to be encoded on the AST somehow
            return ParseResult::Ok(JsAstExpression::StringLiteral(template_literal.clone()));
        },
        JsToken::LiteralBoolean(boolean_value) => {
            parser_state.next();
            return ParseResult::Ok(JsAstExpression::BooleanLiteral(*boolean_value));
        },
        JsToken::Identifier(ident) => {
            parser_state.next();
            return ParseResult::Ok(JsAstExpression::Identifier(JsAstIdentifier { name: ident.clone() }));
        },
        JsToken::OpenBrace => {
            return parse_object_literal(tokens, parser_state);
        },
        JsToken::OpenBracket => {
            return parse_array_literal(tokens, parser_state);
        },
        JsToken::KeyWordFunction => {  //(anonymous) functions can also be an expression in JS
            parser_state.next();

            let name = match &tokens[parser_state.cursor].token {
                JsToken::OpenParenthesis => {
                    //This is an anonymous function
                    None
                },
                JsToken::Identifier(ident) => {
                    parser_state.next();
                    Some(ident.clone())
                },
                _ => todo!(), //TODO: some kind of error
            };

            let parameters = parse_function_parameters(tokens, parser_state)?;

            expect(tokens, parser_state, JsToken::OpenBrace)?;

            let script = parse_script(tokens, parser_state)?;
            return ParseResult::Ok(JsAstExpression::FunctionExpression(JsAstFunctionExpression { name, parameters, script: Rc::from(script) }));
        },
        JsToken::KeyWordNew => {
            parser_state.next();

            //To use something with "new" it needs to be "constructable". For now we are happy with any function. However, we do already
            //take the parsing rules into account. i.e. as opposed to function parsing, "new" has higher precedence than "." , so "new a.b()"
            //will make a new a, and call b on it.

            let function_expression = Rc::from(match &tokens[parser_state.cursor].token {
                JsToken::OpenParenthesis => {
                    parser_state.next();
                    pratt_parse_expression(tokens, parser_state, 0, true)?
                },
                JsToken::Identifier(ident) => {
                    parser_state.next();
                    JsAstExpression::Identifier(JsAstIdentifier { name: ident.clone() } )
                },
                _ => {
                    todo!(); //TODO: this should be an error
                }
            });

            let arguments = match &tokens[parser_state.cursor].token {
                JsToken::OpenParenthesis => {
                    parser_state.next();
                    parse_list_of_arguments(tokens, parser_state)?
                },
                _ => {
                    //Arguments in object construction are optional (if the constructor has no arguments)
                    Vec::new()
                }
            };

            return ParseResult::Ok(JsAstExpression::ObjectCreation(JsAstObjectCreation { constructor: JsAstFunctionCall { function_expression, arguments } }));
        }
        JsToken::OpenParenthesis => {

            let is_arrow_function_parameter_list = 'scan: {
                let mut lookahead_idx = parser_state.cursor;
                let mut depth = 0;

                while lookahead_idx < tokens.len() {
                    match tokens[lookahead_idx].token {
                        JsToken::OpenParenthesis | JsToken::OpenBracket | JsToken::OpenBrace => depth += 1,
                        JsToken::CloseParenthesis | JsToken::CloseBracket | JsToken::CloseBrace => {
                            depth -= 1;
                            if depth == 0 {
                                break 'scan lookahead_idx+1 < tokens.len() && tokens[lookahead_idx+1].token == JsToken::Arrow
                            }
                        },
                        _ => {},
                    }
                    lookahead_idx += 1;
                }
                break 'scan false
            };

            if is_arrow_function_parameter_list {
                let parameters = parse_function_parameters(tokens, parser_state)?;
                expect(tokens, parser_state, JsToken::Arrow)?;
                let (_, right_bp) = infix_binding_power(&JsToken::Arrow).unwrap();
                return parse_arrow_function_body(tokens, parser_state, parameters, right_bp);
            }

            parser_state.next();

            let expression = pratt_parse_expression(tokens, parser_state, 0, false)?;
            match &tokens[parser_state.cursor].token {
                JsToken::CloseParenthesis => {
                    parser_state.next();
                    return ParseResult::Ok(expression);
                },
                _ => todo!()
            }
        },
        JsToken::RegexLiteral(regex_literal) => {
            parser_state.next();
            return ParseResult::Ok(JsAstExpression::RegexLiteral(JsAstRegexLiteral { regex: regex_literal.clone() }));
        },
        token @ JsToken::KeyWordTypeOf => {
            parser_state.next();
            let expression = pratt_parse_expression(tokens, parser_state, prefix_binding_power(token), true)?;
            return ParseResult::Ok(JsAstExpression::TypeOf(JsAstTypeOf { expression: Rc::from(expression) }));
        },
        token @ JsToken::KeyWordDelete => {
            parser_state.next();
            let expression = pratt_parse_expression(tokens, parser_state, prefix_binding_power(token), true)?;
            return ParseResult::Ok(JsAstExpression::Delete(JsAstDelete { expression: Rc::from(expression) }));
        },
        token @ JsToken::KeyWordVoid => {
            parser_state.next();
            let expression = pratt_parse_expression(tokens, parser_state, prefix_binding_power(token), true)?;
            return ParseResult::Ok(JsAstExpression::Void(JsAstVoid { expression: Rc::from(expression) }));
        },
        token @ (JsToken::Increment | JsToken::Decrement) => {
            parser_state.next();
            let operand = pratt_parse_expression(tokens, parser_state, prefix_binding_power(token), true)?;
            let op = match token {
                JsToken::Increment => JsUnOp::PrefixIncrement,
                JsToken::Decrement => JsUnOp::PrefixDecrement,
                _ => unreachable!(),
            };
            return ParseResult::Ok(JsAstExpression::UnaryOp(JsAstUnOp { op, operand: Rc::from(operand) }));
        },
        _ => todo!(),
    }
}


fn convert_left_side_of_assign(current_left_size: JsAstExpression) -> JsAstAssignmentPattern {
    return match current_left_size {
        JsAstExpression::ArrayLiteral(literal) => {
            let mut targets = Vec::new();

            for item in literal.elements {
                match item {
                    JsAstArrayLiteralMember::Normal(js_ast_expression) => {
                        match js_ast_expression {
                            JsAstExpression::Identifier(target) => {
                                targets.push(target);
                            },
                            _ => {
                                todo!(); //TODO: some kind of error
                            }
                        }
                    },
                    JsAstArrayLiteralMember::Spread(_) => {
                        todo!(); //TODO: implement
                    }
                }
            }
            JsAstAssignmentPattern::Array(targets)
        }
        JsAstExpression::ObjectLiteral(literal) => {
            let mut properties = Vec::new();
            let mut rest = None;

            for member in literal.members {
                if rest.is_some() {
                    todo!(); //TODO: some kind of error (the rest element has to be the last one)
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
            JsAstAssignmentPattern::Object { properties, rest }
        },
        _ => {
            JsAstAssignmentPattern::Target(Rc::from(current_left_size))
        },
    };
}


fn parse_arrow_function_body(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState,
                             parameters: Vec<JsAstFunctionParameter>, right_bp: u8) -> ParseResult<JsAstExpression> {
    let script = match &tokens[parser_state.cursor].token {
        JsToken::OpenBrace => {
            parser_state.next();
            parse_script(tokens, parser_state)?
        },
        _ => {
            let rhs = pratt_parse_expression(tokens, parser_state, right_bp, true)?;
            vec![JsAstStatement::Return(Some(rhs))]
        }
    };
    return ParseResult::Ok(JsAstExpression::FunctionExpression(JsAstFunctionExpression { name: None, parameters, script: Rc::from(script) }));
}


fn convert_left_side_of_arrow(tokens: &Vec<JsTokenWithLocation>, parser_state: &ParserState, left_side: &JsAstExpression) -> ParseResult<Vec<JsAstFunctionParameter>> {
    return match left_side {
        JsAstExpression::Identifier(identifier) => {
            let pattern = JsAstAssignmentPattern::Target(Rc::from(JsAstExpression::Identifier(identifier.clone())));
            ParseResult::Ok(vec![JsAstFunctionParameter { pattern: Rc::from(pattern), default: None, rest: false }])
        },
        _ => {
            ParseResult::Err(ParseError::error_for_token(ParseErrorType::IdentierExpected, tokens, parser_state))
        },
    };
}


fn keyword_token_as_property_name(token: &JsToken) -> Option<String> {
    //keywords are valid property names in js objects, so we have this method to convert them

    let name = match token {
        JsToken::KeyWordVar => "var",
        JsToken::KeyWordLet => "let",
        JsToken::KeyWordConst => "const",
        JsToken::KeyWordFunction => "function",
        JsToken::KeyWordReturn => "return",
        JsToken::KeyWordIf => "if",
        JsToken::KeyWordElse => "else",
        JsToken::KeyWordNew => "new",
        JsToken::KeyWordWhile => "while",
        JsToken::KeyWordFor => "for",
        JsToken::KeyWordTypeOf => "typeof",
        JsToken::KeyWordIn => "in",
        JsToken::KeyWordTry => "try",
        JsToken::KeyWordCatch => "catch",
        JsToken::KeyWordFinally => "finally",
        JsToken::KeyWordThrow => "throw",
        JsToken::KeyWordDelete => "delete",
        JsToken::KeyWordVoid => "void",
        _ => return None,
    };
    return Some(name.to_string());
}


fn parse_object_literal(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstExpression> {
    expect(tokens, parser_state, JsToken::OpenBrace)?;

    let mut members = Vec::new();
    let mut first = true;
    let mut current_property_expression;
    loop {

        match &tokens[parser_state.cursor].token {
            JsToken::CloseBrace => {
                parser_state.next();
                break;
            },
            JsToken::Comma => {
                if first {
                    todo!(); //TODO: this should be an error
                }
                parser_state.next();
            },
            _ => {
                if !first {
                    todo!(); //TODO: this should be an error, because we expect a comma
                }
                //the first time we don't expect a comma, so we just don't do anything here
            },
        }

        if matches!(&tokens[parser_state.cursor].token, JsToken::Identifier(name) if name == "get") {
            match &tokens[parser_state.cursor + 1].token {
                JsToken::Identifier(getter_function_name) => {
                    parser_state.next(); //skip the "get"
                    parser_state.next();

                    let method = parse_method_shorthand(tokens, parser_state)?;
                    if method.parameters.len() != 0 {
                        return ParseResult::Err(ParseError::error_for_token(ParseErrorType::UnexpectedToken, tokens, parser_state));
                    }

                    let property = JsAstExpression::StringLiteral(getter_function_name.clone());
                    members.push(JsAstObjectLiteralMember::Getter(property, method));
                    first = false;
                    continue;
                },
                _ => {}
            }
        }
        if matches!(&tokens[parser_state.cursor].token, JsToken::Identifier(name) if name == "set") {
            match &tokens[parser_state.cursor + 1].token {
                JsToken::Identifier(setter_function_name) => {
                    parser_state.next(); //skip the "set"
                    parser_state.next();

                    let method = parse_method_shorthand(tokens, parser_state)?;
                    if method.parameters.len() != 1 || method.parameters[0].rest {
                        return ParseResult::Err(ParseError::error_for_token(ParseErrorType::UnexpectedToken, tokens, parser_state));
                    }

                    let property = JsAstExpression::StringLiteral(setter_function_name.clone());
                    members.push(JsAstObjectLiteralMember::Setter(property, method));
                    first = false;
                    continue;
                },
                _ => {}
            }
        }

        if let Some(keyword_name) = keyword_token_as_property_name(&tokens[parser_state.cursor].token) {
            parser_state.next();
            current_property_expression = JsAstExpression::StringLiteral(keyword_name);
        } else {
            match &tokens[parser_state.cursor].token {
                JsToken::Identifier(property_name) => {
                    parser_state.next();
                    current_property_expression = JsAstExpression::StringLiteral(property_name.clone());
                },
                JsToken::LiteralString(property_name) => {
                    parser_state.next();
                    current_property_expression = JsAstExpression::StringLiteral(property_name.clone());
                },
                JsToken::Number(number) => {
                    parser_state.next();
                    current_property_expression = JsAstExpression::NumericLiteral(*number);
                },
                JsToken::CloseBrace => { //This is possible due to allowing trailing comma's
                    parser_state.next();
                    break;
                },
                JsToken::Ellipsis => {
                    parser_state.next();
                    let expression = pratt_parse_expression(tokens, parser_state, 0, true)?;
                    members.push(JsAstObjectLiteralMember::Spread(expression));
                    first = false;
                    continue;
                },
                _ => {
                    todo!(); //TODO: are there any valid cases for this?
                },
            }
        }

        match &tokens[parser_state.cursor].token {
            JsToken::Colon => {
                parser_state.next();
            },
            JsToken::OpenParenthesis => {
                let method_ast = parse_method_shorthand(tokens, parser_state)?;
                members.push(JsAstObjectLiteralMember::Property(current_property_expression, JsAstExpression::FunctionExpression(method_ast)));
                first = false;
                continue;
            },
            _ => {
                todo!(); //TODO: handle the case where a shorthand is used (i.e. {a} to mean { a : a })
            },
        }

        let expression = pratt_parse_expression(tokens, parser_state, 0, true)?;
        members.push(JsAstObjectLiteralMember::Property(current_property_expression, expression));

        first = false;
    }
    return ParseResult::Ok(JsAstExpression::ObjectLiteral(JsAstObjectLiteral { members: members }));
}


fn parse_method_shorthand(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstFunctionExpression> {
    let parameters = parse_function_parameters(tokens, parser_state)?;

    expect(tokens, parser_state, JsToken::OpenBrace)?;
    let script = parse_script(tokens, parser_state)?;

    return ParseResult::Ok(JsAstFunctionExpression { name: None, parameters, script: Rc::from(script) })
}


fn parse_array_literal(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstExpression> {
    expect(tokens, parser_state, JsToken::OpenBracket)?;

    let mut elements = Vec::new();
    let mut first = true;
    loop {

        match &tokens[parser_state.cursor].token {
            JsToken::CloseBracket => {
                parser_state.next();
                break;
            },
            JsToken::Comma => {
                if first {
                    todo!(); //TODO: this should be an error
                }
                parser_state.next();
            },
            _ => {
                if !first {
                    todo!(); //TODO: this should be an error, because we expect a comma
                }
                //the first time we don't expect a comma, so we just don't do anything here
            }
        }

        if !first {
            //if there was a trailing comma, we can see a close bracket here
            match &tokens[parser_state.cursor].token {
                JsToken::CloseBracket => {
                    parser_state.next();
                    break;
                },
                _ => {},
            }
        }

        match &tokens[parser_state.cursor].token {
            JsToken::Ellipsis => {
                parser_state.next();
                let expression = pratt_parse_expression(tokens, parser_state, 0, true)?;
                elements.push(JsAstArrayLiteralMember::Spread(expression));
            },
            _ => {
                let expression = pratt_parse_expression(tokens, parser_state, 0, true)?;
                elements.push(JsAstArrayLiteralMember::Normal(expression));
            },
        }

        first = false;
    }
    return ParseResult::Ok(JsAstExpression::ArrayLiteral(JsAstArrayLiteral { elements: elements }));
}


fn parse_list_of_arguments(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<Vec<JsAstFunctionCallArgument>> {
    let mut arguments = Vec::new();
    let mut first = true;

    loop {
        if parser_state.has_ended() {
            return ParseResult::Err(ParseError::error_for_token(ParseErrorType::EOF, tokens, parser_state))
        };

        match &tokens[parser_state.cursor].token {
            JsToken::CloseParenthesis => {
                parser_state.next();
                break;
            },
            JsToken::Comma => {
                if first {
                    todo!(); //TODO: raise a parsing failed error
                }
                parser_state.next();
            },
            _ => {
                if !first {
                    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::ExpectedEndOfArgumentList, tokens, parser_state))
                }
            },
        }

        if !first {
            //if there was a trailing comma, we can see a close parenthesis here
            match &tokens[parser_state.cursor].token {
                JsToken::CloseParenthesis => {
                    parser_state.next();
                    break;
                },
                _ => {},
            }
        }

        let has_ellipsis = match &tokens[parser_state.cursor].token {
            JsToken::Ellipsis => {
                parser_state.next();
                true
            },
            _ => { false },
        };

        let expression = pratt_parse_expression(tokens, parser_state, 0, true)?;

        if has_ellipsis {
            arguments.push(JsAstFunctionCallArgument::Spread(expression));
        } else {
            arguments.push(JsAstFunctionCallArgument::Normal(expression));
        }

        first = false;
    }

    return ParseResult::Ok(arguments);
}


fn prefix_binding_power(token: &JsToken) -> u8 {
    match token {
        JsToken::Plus => 99,
        JsToken::Minus => 99,
        JsToken::ExclamationMark => 99,
        JsToken::BitWiseNot => 99,
        JsToken::KeyWordVoid => 99,
        JsToken::KeyWordDelete => 99,
        JsToken::KeyWordTypeOf => 99,
        JsToken::Increment => 99,
        JsToken::Decrement => 99,
        _ => todo!(),
    }
}


fn infix_binding_power(token: &JsToken) -> Option<(u8, u8)> {
    let powers = match token {
        JsToken::Comma => (0, 1),
        JsToken::Assign => (2, 1),
        JsToken::Arrow => (2, 1),
        JsToken::CompoundAssignAdd => (2, 1),
        JsToken::CompoundAssignMinus => (2, 1),
        JsToken::CompoundAssignTimes => (2, 1),
        JsToken::CompoundAssignDiv => (2, 1),
        JsToken::CompoundAssignBitWiseOr => (2, 1),
        JsToken::CompoundAssignBitWiseXor => (2, 1),
        JsToken::CompoundAssignBitWiseAnd => (2, 1),
        JsToken::QuestionMark => (3, 2),
        JsToken::LogicalOr => (4, 5),
        JsToken::NullishCoalescing => (4, 5),
        JsToken::LogicalAnd => (6, 7),
        JsToken::BitWiseOr => (8, 9),
        JsToken::BitWiseXor => (10, 11),
        JsToken::BitWiseAnd => (12, 13),
        JsToken::Equals => (14, 15),
        JsToken::EqualsStrict => (14, 15),
        JsToken::NotEquals => (14, 15),
        JsToken::NotEqualsStrict => (14, 15),
        JsToken::Smaller => (16, 17),
        JsToken::Bigger => (16, 17),
        JsToken::SmallerOrEqual => (16, 17),
        JsToken::BiggerOrEqual => (16, 17),
        JsToken::KeyWordIn => (16, 17),
        JsToken::LeftShift => (18, 19),
        JsToken::RightShift => (18, 19),
        JsToken::UnsignedRightShift => (18, 19),
        JsToken::Plus => (20, 21),
        JsToken::Minus => (20, 21),
        JsToken::Star => (22, 23),
        JsToken::ForwardSlash => (22, 23),
        JsToken::Remainder => (22, 23),
        JsToken::Dot => (100, 101),
        JsToken::OpenParenthesis => (100, 101),
        JsToken::TemplateLiteral(_) => (100, 101),
        JsToken::OptionalChainer => (100, 101),
        JsToken::Increment => (110, 111),
        JsToken::Decrement => (110, 111),
        _ => return None,
    };
    return Some(powers);
}


fn parse_function_declaration(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstFunctionDeclaration> {
    let function_name = match &tokens[parser_state.cursor].token {
        JsToken::Identifier(ident) => {
            parser_state.next();
            ident
        },
        _ => {
            todo!(); //TODO: this should probably always be a "function name expected" error
        }
    };

    let parameters = parse_function_parameters(tokens, parser_state)?;

    expect(tokens, parser_state, JsToken::OpenBrace)?;

    let script = parse_script(tokens, parser_state)?;
    return ParseResult::Ok(JsAstFunctionDeclaration { name: function_name.clone(), parameters, script: Rc::from(script) })
}


fn parse_function_parameters(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<Vec<JsAstFunctionParameter>> {
    expect(tokens, parser_state, JsToken::OpenParenthesis)?;

    let mut parameters = Vec::new();
    loop {

        let has_rest_operator = match &tokens[parser_state.cursor].token {
            JsToken::Ellipsis => { parser_state.next(); true },
            _ => false,
        };

        let pattern = match &tokens[parser_state.cursor].token {
            JsToken::Identifier(ident) => {
                parser_state.next();
                JsAstAssignmentPattern::Target(Rc::from(JsAstExpression::Identifier(JsAstIdentifier { name: ident.clone() })))
            },
            JsToken::OpenBrace => {
                convert_left_side_of_assign(parse_object_literal(tokens, parser_state)?)
            },
            JsToken::OpenBracket => {
                convert_left_side_of_assign(parse_array_literal(tokens, parser_state)?)
            },
            JsToken::CloseParenthesis => {
                if !has_rest_operator {
                    parser_state.next();
                    break;
                } else {
                    todo!(); //TODO: some kind of error
                }
            },
            _ => {
                todo!(); //TODO: some kind of error
            }
        };

        let default = match &tokens[parser_state.cursor].token {
            JsToken::Assign => {
                if has_rest_operator { //a rest parameter is not allowed to have a default
                    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::UnexpectedToken, tokens, parser_state));
                }

                parser_state.next();
                Some(Rc::from(pratt_parse_expression(tokens, parser_state, 0, true)?))
            },
            _ => {
                None
            }
        };

        parameters.push(JsAstFunctionParameter { pattern: Rc::from(pattern), default, rest: has_rest_operator });

        match &tokens[parser_state.cursor].token {
            JsToken::Comma => {
                if has_rest_operator {
                    //A rest parameter has to be the last one
                    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::UnexpectedToken, tokens, parser_state));
                }

                parser_state.next();
            },
            JsToken::CloseParenthesis => {
                parser_state.next();
                break;
            }
            _ => {
                todo!(); //TODO: this should be an error (function parameters expected)
            },
        }
    }

    return ParseResult::Ok(parameters);
}


fn parse_conditional(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstStatement> {
    expect(tokens, parser_state, JsToken::OpenParenthesis)?;
    let condition = pratt_parse_expression(tokens, parser_state, 0, false)?;
    expect(tokens, parser_state, JsToken::CloseParenthesis)?;

    let script = match tokens[parser_state.cursor].token {
        JsToken::OpenBrace => {
            parser_state.next();
            parse_script(tokens, parser_state)?
        },
        _ => {
            match parse_statement(tokens, parser_state)? {
                Some(statement) => {
                    vec![statement]
                },
                None => {
                    todo!() //TODO: this should be an error
                },
            }
        }
    };

    let else_present = !parser_state.has_ended() &&
        match tokens[parser_state.cursor].token {
            JsToken::KeyWordElse => {
                parser_state.next();
                true
            }
            _ => { false }
    };

    let else_script;
    if else_present {

        else_script = match tokens[parser_state.cursor].token {
            JsToken::OpenBrace => {
                parser_state.next();

                Some(Rc::from(parse_script(tokens, parser_state)?))
            },
            _ => {
                match parse_statement(tokens, parser_state)? {
                    Some(statement) => {
                        Some(Rc::from(vec![statement]))
                    },
                    None => {
                        todo!() //TODO: this should be an error
                    },
                }
            }
        }

    } else {
        else_script = None;
    }

    return ParseResult::Ok(JsAstStatement::Conditional(JsAstConditional { condition: Rc::from(condition), script: Rc::from(script), else_script }));
}


fn parse_while_loop(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstStatement> {
    expect(tokens, parser_state, JsToken::OpenParenthesis)?;

    let condition = pratt_parse_expression(tokens, parser_state, 0, false)?;

    expect(tokens, parser_state, JsToken::CloseParenthesis)?;
    expect(tokens, parser_state, JsToken::OpenBrace)?;

    let script = parse_script(tokens, parser_state)?;

    return ParseResult::Ok(JsAstStatement::While(JsAstWhile { condition: Rc::from(condition), script: Rc::from(script) }));
}


fn parse_try_catch(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstStatement> {
    expect(tokens, parser_state, JsToken::OpenBrace)?;

    let script = Rc::from(parse_script(tokens, parser_state)?);

    let (catch_script, target) = match tokens[parser_state.cursor].token {
        JsToken::KeyWordCatch => {
            parser_state.next();

            let target = match tokens[parser_state.cursor].token {
                JsToken::OpenParenthesis => {
                    parser_state.next();

                    let identifier = match &tokens[parser_state.cursor].token {
                        JsToken::Identifier(ident) => {
                            parser_state.next();
                            expect(tokens, parser_state, JsToken::CloseParenthesis)?;
                            ident.clone()
                        },
                        _ => {
                            todo!(); //TODO: patters are also possible here
                        }
                    };

                    Some(identifier)
                },
                _ => {
                    None // exception definition is optional, you can also just directly have a block
                },
            };

            expect(tokens, parser_state, JsToken::OpenBrace)?;

            (Some(Rc::from(parse_script(tokens, parser_state)?)), target)
        },
        _ => {
            (None, None)
        }
    };

     let finally_script = match tokens[parser_state.cursor].token {
        JsToken::KeyWordFinally => {
            parser_state.next();
            expect(tokens, parser_state, JsToken::OpenBrace)?;

            Some(Rc::from(parse_script(tokens, parser_state)?))
        },
        _ => { None }
    };

    return ParseResult::Ok(JsAstStatement::TryCatch(JsAstTryCatch { script, target, catch_script, finally_script }));
}


fn parse_for_loop(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<JsAstStatement> {
    expect(tokens, parser_state, JsToken::OpenParenthesis)?;

    parser_state.in_is_allowed = false;

    let (initial_declarations, initial_expression) = match &tokens[parser_state.cursor].token {
        decl_keyword @ (JsToken::KeyWordVar | JsToken::KeyWordLet | JsToken::KeyWordConst) => {
            parser_state.next();

            let decl_type = match decl_keyword {
                JsToken::KeyWordVar => { DeclType::Var },
                JsToken::KeyWordLet => { DeclType::Let },
                JsToken::KeyWordConst => { DeclType::Const },
                _ => { unreachable!(); }
            };

            let initial_declarations = Rc::from(parse_declaration(tokens, parser_state, decl_type)?);
            (Some(initial_declarations), None)
        },
        JsToken::Semicolon => {
            (None, None)
        },
        _ => {
            let initial_expression = Rc::from(pratt_parse_expression(tokens, parser_state, 0, false)?);
            (None, Some(initial_expression))
        }
    };

    parser_state.in_is_allowed = true;

    let is_for_of = matches!(&tokens[parser_state.cursor].token, JsToken::Identifier(ident) if ident == "of");

    match &tokens[parser_state.cursor].token {
        JsToken::Semicolon => {
            parser_state.next();
        },
        token if *token == JsToken::KeyWordIn || is_for_of => {
            parser_state.next();

            let iteration_target = Rc::from(pratt_parse_expression(tokens, parser_state, 0, false)?);
            expect(tokens, parser_state, JsToken::CloseParenthesis)?;
            expect(tokens, parser_state, JsToken::OpenBrace)?;
            let script = Rc::from(parse_script(tokens, parser_state)?);

            return ParseResult::Ok(JsAstStatement::ForEach(JsAstForEach { initial_expression, initial_declarations, iteration_target, script, is_for_of }));
        },
        _ => {
            todo!(); //TODO: this should be an error
        }
    }

    parser_state.in_is_allowed = true;

    let loop_condition_present = match tokens[parser_state.cursor].token {
        JsToken::Semicolon => false,
        _ => true,
    };
    let loop_condition = if loop_condition_present {
        Some(Rc::from(pratt_parse_expression(tokens, parser_state, 0, false)?))
    } else {
        None
    };
    expect(tokens, parser_state, JsToken::Semicolon)?;

    let next_step_expression_present = match tokens[parser_state.cursor].token {
        JsToken::CloseParenthesis => false,
        _ => true,
    };
    let next_step_expression = if next_step_expression_present {
        Some(Rc::from(pratt_parse_expression(tokens, parser_state, 0, false)?))
    } else {
        None
    };
    expect(tokens, parser_state, JsToken::CloseParenthesis)?;
    expect(tokens, parser_state, JsToken::OpenBrace)?;

    let script = Rc::from(parse_script(tokens, parser_state)?);
    return ParseResult::Ok(JsAstStatement::For(JsAstFor { initial_declarations, initial_expression, loop_condition, next_step_expression, script }));
}


fn parse_script(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState) -> ParseResult<Script> {
    let mut script = Vec::new();
    loop {
        match tokens[parser_state.cursor].token {
            JsToken::CloseBrace => {
                parser_state.next();
                return ParseResult::Ok(script);
            },
            _ => {},
        }

        let statement = parse_statement(tokens, parser_state)?;
        if statement.is_some() {
            script.push(statement.unwrap());
        }
    }
}


fn parse_declaration(tokens: &Vec<JsTokenWithLocation>, parser_state: &mut ParserState, decl_type: DeclType) -> ParseResult<Vec<JsAstDeclaration>> {
    let mut declarations = Vec::new();

    loop {
        if parser_state.has_ended() { return ParseResult::Err(ParseError::error_for_token(ParseErrorType::EOF, tokens, parser_state)) };

        let declared_item = match &tokens[parser_state.cursor].token {
            JsToken::Identifier(ident) => {
                parser_state.next();
                JsAstExpression::Identifier(JsAstIdentifier { name: ident.clone() })
            },
            JsToken::OpenBrace => {
                parse_object_literal(tokens, parser_state)?
            },
            JsToken::OpenBracket => {
                parse_array_literal(tokens, parser_state)?
            },
             _ => todo!(),
        };

        let next_token = if parser_state.has_ended() {
            None
        } else {
            Some(&tokens[parser_state.cursor].token)
        };

        match next_token {
            Some(JsToken::Assign) => {
                parser_state.next();

                let expression = pratt_parse_expression(tokens, parser_state, 0, true)?;
                let left_side = convert_left_side_of_assign(declared_item);
                let assignment = Some(JsAstAssign { left: left_side, right: Rc::from(expression) });
                declarations.push(JsAstDeclaration { variable: None, assignment, decl_type });

                if !parser_state.has_ended() && tokens[parser_state.cursor].token == JsToken::Comma {
                    //this means another declaration is following this one
                    parser_state.next();
                    continue;
                }
                break;
            },
            Some(JsToken::Comma) => {
                if decl_type == DeclType::Const {
                    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::MissingInitializerInConst, tokens, parser_state));
                }
                parser_state.next();
                let js_ast_identifier = match declared_item {
                    JsAstExpression::Identifier(js_ast_identifier) => js_ast_identifier,
                    _ => {
                        todo!(); //TODO: this should be an error (we have something like a destructuring pattern but no assignment)
                    }
                };
                declarations.push(JsAstDeclaration { variable: Some(js_ast_identifier), assignment: None, decl_type });
                continue;
            },
            _ => {
                let followed_by_in_or_of = matches!(next_token, Some(JsToken::KeyWordIn)) || matches!(next_token, Some(JsToken::Identifier(ident)) if ident == "of");

                if decl_type == DeclType::Const && !followed_by_in_or_of {
                    return ParseResult::Err(ParseError::error_for_token(ParseErrorType::MissingInitializerInConst, tokens, parser_state));
                }
                let js_ast_identifier = match declared_item {
                    JsAstExpression::Identifier(js_ast_identifier) => js_ast_identifier,
                    _ => {
                        todo!(); //TODO: this should be an error (we have something like a destructuring pattern but no assignment)
                    }
                };
                declarations.push(JsAstDeclaration { variable: Some(js_ast_identifier), assignment: None, decl_type });
                break;
            },
        };
    }

    return ParseResult::Ok(declarations);
}
