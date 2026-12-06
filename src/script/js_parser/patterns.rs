use std::rc::Rc;

use crate::script::js_ast::*;

pub(super) fn expression_to_assignment_pattern(current_left_size: JsAstExpression) -> JsAstAssignmentPattern {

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

