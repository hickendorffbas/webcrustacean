use std::collections::HashMap;
use std::rc::Rc;

use crate::script;

use super::js_interpreter::JsInterpreter;
use super::js_values::{
    JsArray,
    JsBuiltinFunction,
    JsError,
    JsHeapObject,
    JsFunction,
    JsFunctionParameter,
    JsReference,
    JsObject,
    JsPropertyValue,
    JsValue,
};


pub type Script = Vec<JsAstStatement>;


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstStatement {
    Expression(JsAstExpression),
    Declaration(Vec<JsAstDeclaration>),
    FunctionDeclaration(JsAstFunctionDeclaration),  //TODO: a function declaration is not a statement, technically, but we pretend it is for now
                                                    //      (it actually is a "source element", a statement is also a source element)
    Return(Option<JsAstExpression>),                //TODO: it might make more sense to have return seperately on the function declaration ast node,
                                                    //      but of type JsAstStatement::Expression, instead of type JsAstStatement::Return
    Conditional(JsAstConditional),
    While(JsAstWhile),
    For(JsAstFor),
    ForEach(JsAstForEach),
    TryCatch(JsAstTryCatch),
    Throw(JsAstThrow),
    Block(Script),
}
impl JsAstStatement {
    pub fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {
        //returns a boolean saying whether to run the next statement

        match self {
            JsAstStatement::Expression(expression) => {
                let _ = expression.execute(js_interpreter);
            },
            JsAstStatement::Declaration(declarations) => {
                for decl in declarations {
                    decl.execute(js_interpreter);
                }
            },
            JsAstStatement::Return(return_expression) => {
                if return_expression.is_some() {
                    let value = return_expression.as_ref().unwrap().execute(js_interpreter);
                    js_interpreter.register_return_value(value);
                } else {
                    js_interpreter.register_return_value(JsValue::Undefined);
                }
                return false;
            },
            JsAstStatement::FunctionDeclaration(function_declaration) => { function_declaration.execute(js_interpreter); },
            JsAstStatement::Conditional(condition_expression) => { return condition_expression.execute(js_interpreter); },
            JsAstStatement::While(while_statement) => { return while_statement.execute(js_interpreter); },
            JsAstStatement::For(for_statement) => { return for_statement.execute(js_interpreter); },
            JsAstStatement::ForEach(for_statement) => { return for_statement.execute(js_interpreter); },
            JsAstStatement::TryCatch(try_catch) => { return try_catch.execute(js_interpreter); },
            JsAstStatement::Throw(throw) => { return throw.execute(js_interpreter); },
            JsAstStatement::Block(block_script) => { return js_interpreter.run_script(block_script); },
        }
        return true;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstFunctionDeclaration {
    pub name: String,
    pub parameters: Vec<JsAstFunctionParameter>,
    pub script: Rc<Script>,
}
impl JsAstFunctionDeclaration {
    fn execute(&self, js_interpreter: &mut JsInterpreter) {
        let parameters = self.parameters.iter().map(|parameter| parameter.execute()).collect();
        let function = JsFunction { script: Some(self.script.clone()), parameters, builtin: None };

        let address = js_interpreter.add_new_heap_item(JsHeapObject::Object(JsObject::make_function(function)));
        js_interpreter.set_reference(JsReference::Variable(self.name.clone()), JsValue::Address(address));
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstFunctionExpression {
    #[allow(unused)] pub name: Option<String>, //TODO: currently unused, but function expressions with a name exist
    pub parameters: Vec<JsAstFunctionParameter>,
    pub script: Rc<Script>,
}
impl JsAstFunctionExpression {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let parameters = self.parameters.iter().map(|parameter| parameter.execute()).collect();
        let function = JsFunction { script: Some(self.script.clone()), parameters, builtin: None };
        let address = js_interpreter.add_new_heap_item(JsHeapObject::Object(JsObject::make_function(function)));
        return JsValue::Address(address);
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstTryCatch {
    pub script: Rc<Script>,
    #[allow(unused)] pub target: Option<String>,
    #[allow(unused)] pub catch_script: Option<Rc<Script>>,
    pub finally_script: Option<Rc<Script>>,
}
impl JsAstTryCatch {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {
        //TODO: since we don't have exceptions, we just run the script and the finally script for now
        let keep_going = js_interpreter.run_script(&self.script);
        if self.finally_script.is_some() {
            if !js_interpreter.run_script(self.finally_script.as_ref().unwrap()) {
                return false;
            }
        }
        return keep_going;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstConditional {
    pub condition: Rc<JsAstExpression>,
    pub script: Rc<Script>,
    pub else_script: Option<Rc<Script>>,
}
impl JsAstConditional {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {
        let result = self.condition.execute(js_interpreter);

        if result.is_thruty() {

            for statement in self.script.iter() {
                let keep_going = statement.execute(js_interpreter);
                if !keep_going {
                    return false;
                }
            };

        } else {

            if self.else_script.is_some() {
                for statement in self.else_script.as_ref().unwrap().iter() {
                    let keep_going = statement.execute(js_interpreter);
                    if !keep_going {
                        return false;
                    }
                };
            }
        }

        return true;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstWhile {
    pub condition: Rc<JsAstExpression>,
    pub script: Rc<Script>,
}
impl JsAstWhile {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {

        loop {
            let condition_result = self.condition.execute(js_interpreter);
            if !condition_result.is_thruty() {
                break;
            }

            for statement in self.script.iter() {
                let keep_going = statement.execute(js_interpreter);
                if !keep_going {
                    return false;
                }
            };
        }

        return true;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstFor {
    //NOTE: we expect either initial expression, or intial declarations because both are allowed in the first expression of the for()
    pub initial_expression: Option<Rc<JsAstExpression>>,
    pub initial_declarations: Option<Rc<Vec<JsAstDeclaration>>>,

    pub loop_condition: Option<Rc<JsAstExpression>>,
    pub next_step_expression: Option<Rc<JsAstExpression>>,
    pub script: Rc<Script>,
}
impl JsAstFor {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {
        if self.initial_declarations.is_some() {
            for node in self.initial_declarations.as_ref().unwrap().iter() {
                node.execute(js_interpreter);
            }
        }

        if self.initial_expression.is_some() {
            self.initial_expression.as_ref().unwrap().execute(js_interpreter);
        }

        loop {
            if self.loop_condition.is_some() {
                let condition_value = self.loop_condition.as_ref().unwrap().execute(js_interpreter);
                if !condition_value.is_thruty() {
                    break;
                }
            }

            for statement in self.script.iter() {
                let keep_going = statement.execute(js_interpreter);
                if !keep_going {
                    return false;
                }
            }

            if self.next_step_expression.is_some() {
                self.next_step_expression.as_ref().unwrap().execute(js_interpreter);
            }
        }

        return true;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstForEach {
    pub initial_expression: Option<Rc<JsAstExpression>>,
    pub initial_declarations: Option<Rc<Vec<JsAstDeclaration>>>,

    pub iteration_target: Rc<JsAstExpression>,
    pub script: Rc<Script>,
    pub is_for_of: bool,
}
impl JsAstForEach {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {
        let iteration_reference = if self.initial_expression.is_some() {
            self.initial_expression.as_ref().unwrap().execute_for_reference(js_interpreter).unwrap()
        } else {
            // In a for ... (in/of) ....  we can only have a single declaration:
            let declaration = self.initial_declarations.as_ref().unwrap().first().unwrap();
            declaration.execute_for_reference()
        };

        let object = self.iteration_target.execute(js_interpreter);

        match &object {
            JsValue::Address(address) => {
                match js_interpreter.get_from_heap(*address) {
                    JsHeapObject::Object(js_object) => {
                        if self.is_for_of {
                            js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                            script::log_js_error(format!("Object is not iterable").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                              //      from setting it (so we can also show stack etc.)
                            return false;
                        }

                        let keys = js_object.members.keys().cloned().collect::<Vec<_>>();

                        for key in keys {
                            js_interpreter.set_reference(iteration_reference.clone(), JsValue::String(key.clone()));
                            for statement in self.script.iter() {
                                let keep_going = statement.execute(js_interpreter);
                                if !keep_going {
                                    return false;
                                }
                            }
                        }
                    },
                    JsHeapObject::Array(array) => {
                        if self.is_for_of {

                            for element in array.elements.clone() {
                                js_interpreter.set_reference(iteration_reference.clone(), element);
                                for statement in self.script.iter() {
                                    let keep_going = statement.execute(js_interpreter);
                                    if !keep_going {
                                        return false;
                                    }
                                }
                            }
                        } else {
                            let length = array.elements.len();

                            for index in 0..length {
                                js_interpreter.set_reference(iteration_reference.clone(), JsValue::String(index.to_string()));
                                for statement in self.script.iter() {
                                    let keep_going = statement.execute(js_interpreter);
                                    if !keep_going {
                                        return false;
                                    }
                                }
                            }
                        }
                    },
                };
            },
            _ => {
                todo!(); //TODO: this should always be an error
            }
        };

        return true;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstTernary {
    pub condition: Rc<JsAstExpression>,
    pub if_true: Rc<JsAstExpression>,
    pub if_false: Rc<JsAstExpression>,
}
impl JsAstTernary {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let result = self.condition.execute(js_interpreter);

        if result.is_thruty() {
            return self.if_true.execute(js_interpreter);
        } else {
            return self.if_false.execute(js_interpreter);
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstBinOp {
    pub op: JsBinOp,
    pub left: Rc<JsAstExpression>,
    pub right: Rc<JsAstExpression>,
    pub is_dot_property_access: bool, //TODO: this is only needed for propertyAccess, we might want to make a seperate AST for that
}
impl JsAstBinOp {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let left_val = self.left.execute(js_interpreter);

        match self.op {
            JsBinOp::Plus => {
                let right_val = self.right.execute(js_interpreter);

                return if matches!(left_val, JsValue::String(_)) || matches!(right_val, JsValue::String(_)) {
                    JsValue::String(left_val.to_js_string() + right_val.to_js_string().as_str())
                } else {
                    JsValue::Number(left_val.to_number() + right_val.to_number())
                };
            },
            JsBinOp::Minus => {
                let right_val = self.right.execute(js_interpreter);
                return JsValue::Number(left_val.to_number() - right_val.to_number());
            },
            JsBinOp::Times => {
                let right_val = self.right.execute(js_interpreter);
                return JsValue::Number(left_val.to_number() * right_val.to_number());
            },
            JsBinOp::Divide => {
                let right_val = self.right.execute(js_interpreter);
                return JsValue::Number(left_val.to_number() / right_val.to_number());
            },
            JsBinOp::Remainder => {
                let right_val = self.right.execute(js_interpreter);
                return JsValue::Number(left_val.to_number() % right_val.to_number());
            },
            JsBinOp::PropertyAccess => {
                let property = if self.is_dot_property_access {
                    match self.right.as_ref() {
                        // when the right hand side of our accessor is an identifier, we don't execute, but just take its name as a string
                        // this is because a.b is equivalent to a["b"]
                        JsAstExpression::Identifier(ident) => { JsValue::String(ident.name.clone()) }
                        _ => { self.right.execute(js_interpreter) }
                    }
                } else {
                    self.right.execute(js_interpreter)
                };

                return access_property(left_val, property, js_interpreter);
            },
            JsBinOp::Equals => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => {
                                return JsValue::Boolean(left_number == right_number);
                            },
                            JsValue::Undefined => return JsValue::Boolean(false),
                            _ => { todo!() }
                        }
                    },
                    JsValue::String(left_string) => {
                        match right_val {
                            JsValue::String(right_string) => {
                                return JsValue::Boolean(left_string == right_string);
                            },
                            JsValue::Undefined => return JsValue::Boolean(false),
                            _ => { todo!() }
                        }
                    },
                    JsValue::Undefined => {
                        match right_val {
                            JsValue::Undefined => return JsValue::Boolean(true),
                            _ => return JsValue::Boolean(false),
                        }
                    },
                    _ => { todo!() }
                }
            },
            JsBinOp::EqualsStrict => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => { return JsValue::Boolean(left_number == right_number); },
                            _ => { return JsValue::Boolean(false); }
                        }
                    },
                    JsValue::String(left_string) => {
                        match right_val {
                            JsValue::String(right_string) => { return JsValue::Boolean(left_string == right_string); },
                            _ => { return JsValue::Boolean(false); }
                        }
                    },
                    JsValue::Undefined => {
                        match right_val {
                            JsValue::Undefined => return JsValue::Boolean(true),
                            _ => return JsValue::Boolean(false),
                        }
                    },
                    _ => { todo!() }
                }
            },
            JsBinOp::NotEquals => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => {
                                return JsValue::Boolean(left_number != right_number);
                            },
                            JsValue::Undefined => return JsValue::Boolean(true),
                            _ => { todo!() }
                        }
                    },
                    JsValue::String(left_string) => {
                        match right_val {
                            JsValue::String(right_string) => {
                                return JsValue::Boolean(left_string != right_string);
                            },
                            JsValue::Undefined => return JsValue::Boolean(true),
                            _ => { todo!() }
                        }
                    },
                    JsValue::Undefined => {
                        match right_val {
                            JsValue::Undefined => return JsValue::Boolean(false),
                            _ => return JsValue::Boolean(true),
                        }
                    },
                    _ => { todo!() }
                }
            },
            JsBinOp::NotEqualsStrict => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => { return JsValue::Boolean(left_number != right_number); },
                            _ => { return JsValue::Boolean(true); }
                        }
                    },
                    JsValue::String(left_string) => {
                        match right_val {
                            JsValue::String(right_string) => { return JsValue::Boolean(left_string != right_string); },
                            _ => { return JsValue::Boolean(true); }
                        }
                    },
                    JsValue::Undefined => {
                        match right_val {
                            JsValue::Undefined => return JsValue::Boolean(false),
                            _ => return JsValue::Boolean(true),
                        }
                    },
                    _ => { todo!() }
                }
            },
            JsBinOp::LogicalAnd => {
                if !left_val.is_thruty() {
                    return left_val;
                }
                return self.right.execute(js_interpreter);
            },
            JsBinOp::LogicalOr => {
                if left_val.is_thruty() {
                    return left_val;
                }
                return self.right.execute(js_interpreter);
            },
            JsBinOp::BitWiseOr => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(num) => {
                        match right_val {
                            JsValue::Number(other_num) => {
                                return JsValue::Number((num as i32 | other_num as i32) as f64);
                            },
                            _ => { todo!() }
                        }
                    },
                    _ => { todo!() }
                }
            },
            JsBinOp::BitWiseXor => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(num) => {
                        match right_val {
                            JsValue::Number(other_num) => {
                                return JsValue::Number((num as i32 ^ other_num as i32) as f64);
                            },
                            _ => { todo!() }
                        }
                    },
                    _ => { todo!() }
                }
            },
            JsBinOp::BitWiseAnd => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(num) => {
                        match right_val {
                            JsValue::Number(other_num) => {
                                return JsValue::Number((num as i32 & other_num as i32) as f64);
                            },
                            _ => { todo!() }
                        }
                    },
                    _ => { todo!() }
                }
            }
            JsBinOp::Comma => {
                return self.right.execute(js_interpreter);
            },
            JsBinOp::LeftShift => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => {
                                return JsValue::Number(((left_number as i32) << right_number as i32) as f64);
                            }
                            _ => todo!(), //TODO: probably needs to be an error
                        }
                    },
                    _ => todo!(), //TODO: probably needs to be an error
                }
            },
            JsBinOp::RightShift => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => {
                                return JsValue::Number((left_number as i32 >> right_number as i32) as f64);
                            }
                            _ => todo!(), //TODO: probably needs to be an error
                        }
                    },
                    _ => todo!(), //TODO: probably needs to be an error
                }
            },
            JsBinOp::UnsignedRightShift => {
                let right_val = self.right.execute(js_interpreter);

                match left_val {
                    JsValue::Number(left_number) => {
                        match right_val {
                            JsValue::Number(right_number) => {
                                return JsValue::Number((left_number as u32 >> right_number as u32) as f64);
                            }
                            _ => todo!(), //TODO: probably needs to be an error
                        }
                    },
                    _ => todo!(), //TODO: probably needs to be an error
                }
            },
            JsBinOp::Bigger => {
                let right_val = self.right.execute(js_interpreter);
                if let (JsValue::String(left_string), JsValue::String(right_string)) = (&left_val, &right_val) {
                    return JsValue::Boolean(left_string > right_string);
                }
                return JsValue::Boolean(left_val.to_number() > right_val.to_number());
            },
            JsBinOp::BiggerOrEqual => {
                let right_val = self.right.execute(js_interpreter);
                if let (JsValue::String(left_string), JsValue::String(right_string)) = (&left_val, &right_val) {
                    return JsValue::Boolean(left_string >= right_string);
                }
                return JsValue::Boolean(left_val.to_number() >= right_val.to_number());
            },
            JsBinOp::Smaller => {
                let right_val = self.right.execute(js_interpreter);
                if let (JsValue::String(left_string), JsValue::String(right_string)) = (&left_val, &right_val) {
                    return JsValue::Boolean(left_string < right_string);
                }
                return JsValue::Boolean(left_val.to_number() < right_val.to_number());
            },
            JsBinOp::SmallerOrEqual => {
                let right_val = self.right.execute(js_interpreter);
                if let (JsValue::String(left_string), JsValue::String(right_string)) = (&left_val, &right_val) {
                    return JsValue::Boolean(left_string <= right_string);
                }
                return JsValue::Boolean(left_val.to_number() <= right_val.to_number());
            },
            JsBinOp::In => {
                let right_val = self.right.execute(js_interpreter);

                match right_val {
                    JsValue::Address(address) => {
                        match js_interpreter.get_from_heap(address) {
                            JsHeapObject::Object(js_object) => {
                                match left_val {
                                    JsValue::String(member_to_check) => {
                                        return JsValue::Boolean(js_object.members.contains_key(&member_to_check));
                                    },
                                    _ => {
                                        todo!(); //TODO: number indexes like "3 in x" , seems to be coerced to a string, other types seem not allowed
                                    }
                                }
                            },
                            JsHeapObject::Array(_) => {
                                js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                                script::log_js_error(format!("target of 'in' should be an object").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                                              //      from setting it (so we can also show stack etc.)
                                return JsValue::Undefined;
                            },
                        }
                    },
                    _ => {
                        js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                        script::log_js_error(format!("target of 'in' should be an object").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                                      //      from setting it (so we can also show stack etc.)
                        return JsValue::Undefined;
                    }
                }
            },
            JsBinOp::InstanceOf => {
                let right_val = self.right.execute(js_interpreter);

                match right_val {
                    JsValue::Address(address) => {
                        match js_interpreter.get_from_heap(address) {
                            JsHeapObject::Object(js_object) => {
                                if js_object.callable.is_none() {
                                    js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                                    script::log_js_error(format!("right side  of 'instanceof' should be a callable object").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                                                                       //      from setting it (so we can also show stack etc.)
                                    return JsValue::Undefined;
                                }
                                if !matches!(left_val, JsValue::Address(_)) {
                                    return JsValue::Boolean(false);
                                }
                                //TODO: walk the prototype chain of left_val and compare with the "prototype" member of right, once objects have prototypes
                                return JsValue::Boolean(false);
                            },
                            _ => {},
                        }
                    },
                    _ => {},
                }
                js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                script::log_js_error(format!("target of 'instanceof' should be an object").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                                      //      from setting it (so we can also show stack etc.)
                return JsValue::Undefined;
            },
            JsBinOp::NullishCoalescing => {
                match left_val {
                    JsValue::Undefined => { //TODO: check for null here as well, once we have null implemented
                        return self.right.execute(js_interpreter);
                    },
                    _ => { return left_val; }
                }
            }
        }
    }
}


fn access_property(object: JsValue, property: JsValue, js_interpreter: &mut JsInterpreter) -> JsValue {
    let object = match object {
        JsValue::Address(address) => {
            js_interpreter.get_from_heap(address)
        },
        _ => {
            js_interpreter.set_error(JsError::ReferenceError);
            script::log_js_error(format!("not a valid object to access").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                    //      from setting it (so we can also show stack etc.)
            return JsValue::Undefined;
        }
    };

    match object {
        JsHeapObject::Object(object) => {
            match property {
                val @ (JsValue::String(_) | JsValue::Number(_) | JsValue::Undefined | JsValue::Boolean(_)) => {
                    match object.members.get(&val.to_js_string()) {
                        Some(value) => {
                            match value {
                                JsPropertyValue::Data(js_value) => {
                                    return js_value.clone();
                                },
                                JsPropertyValue::Accessor { getter, .. } => {
                                    if getter.is_some() {
                                        return call_value(JsValue::Address(getter.unwrap()), &Vec::new(), js_interpreter);
                                    } else {
                                        return JsValue::Undefined;
                                    }
                                },
                            }
                        },
                        None =>  { return JsValue::Undefined; },
                    }
                },
                _ => {
                    todo!(); //TODO: some error?
                }
            }
        },
        JsHeapObject::Array(array) => {
            match property {
                JsValue::Number(number) => {
                    match array.elements.get(number as usize) {
                        Some(value) => { return value.clone() },
                        None => return JsValue::Undefined,
                    }
                },
                _ => {
                    //TODO: there are some standard functions and attributes you can call on an array, not sure how to handle that nicely
                    //      we should probably defer to the same code that an object has in those cases
                    return JsValue::Undefined;
                }
            }
        },
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstAssignmentPattern {
    Target(Rc<JsAstExpression>),
    Object { properties: Vec<JsAstObjectPatternProperty>, rest: Option<JsAstIdentifier> },
    Array(Vec<Option<JsAstIdentifier>>),
}
impl JsAstAssignmentPattern {
    pub fn execute(&self, value_to_assign: JsValue, js_interpreter: &mut JsInterpreter) {
        match self {
            JsAstAssignmentPattern::Target(target) => {
                let assignment_reference = match target.execute_for_reference(js_interpreter) {
                    Some(assignment_reference) => assignment_reference,
                    None => {
                        script::log_js_error("Assignment failed, no valid target"); //TODO: this should include a line number (we need to build that generically)
                        //TODO: we should stop evaluating on these kind of errors, so we should probably return a result or something
                        return
                    },
                };
                js_interpreter.set_reference(assignment_reference, value_to_assign);
            },
            JsAstAssignmentPattern::Object { properties, rest } => {
                let js_object = match value_to_assign {
                    JsValue::Address(address) => {
                        match js_interpreter.get_from_heap(address).clone() {
                            JsHeapObject::Object(js_object) => js_object,
                            _ => todo!(), //TODO: some kind of error
                        }
                    },
                    _ => todo!(), //TODO: some kind of error
                };

                for object_pattern_property in properties {
                    let mut element = access_property(value_to_assign.clone(), JsValue::String(object_pattern_property.property_name.clone()), js_interpreter);

                    match element {
                        JsValue::Undefined => {
                            if object_pattern_property.default.is_some() {
                                element = object_pattern_property.default.as_ref().unwrap().execute(js_interpreter);
                            }
                        },
                        _ => {},
                    }

                    js_interpreter.set_reference(JsReference::Variable(object_pattern_property.target.name.clone()), element);
                }

                if let Some(rest_target) = rest {
                    let rest_members = js_object.members.iter()
                        .filter(|(name, _)| !properties.iter().any(|pattern| pattern.property_name == **name))
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .collect();

                    let address = js_interpreter.add_new_heap_item(JsHeapObject::Object(JsObject { members: rest_members, callable: None }));
                    js_interpreter.set_reference(JsReference::Variable(rest_target.name.clone()), JsValue::Address(address));
                }
            },
            JsAstAssignmentPattern::Array(targets) => {
                let js_array = match value_to_assign {
                    JsValue::Address(address) => {
                        match js_interpreter.get_from_heap(address).clone() {
                            JsHeapObject::Array(js_array) => js_array,
                            _ => todo!(), //TODO: some kind of error
                        }
                    },
                    _ => todo!(), //TODO: some kind of error
                };

                for (index, target) in targets.iter().enumerate() {
                    if target.is_some() {
                        let element = js_array.elements[index].clone();
                        js_interpreter.set_reference(JsReference::Variable(target.as_ref().unwrap().name.clone()), element);
                    }
                }
            },
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstObjectPatternProperty {
    pub property_name: String,
    pub target: JsAstIdentifier,
    pub default: Option<Rc<JsAstExpression>>,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstAssign {
    pub left: JsAstAssignmentPattern,
    pub right: Rc<JsAstExpression>,
}
impl JsAstAssign {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        match &self.left {
            JsAstAssignmentPattern::Target(target) => {
                let assignment_reference = match target.execute_for_reference(js_interpreter) {
                    Some(assignment_reference) => assignment_reference,
                    None => {
                        script::log_js_error("Assignment failed, no valid target"); //TODO: this should include a line number (we need to build that generically)
                        //TODO: we should stop evaluating on these kind of errors, so we should probably return a result or something
                        return JsValue::Undefined;
                    },
                };
                let value = self.right.execute(js_interpreter);
                js_interpreter.set_reference(assignment_reference, value.clone());
                return value;
            },
            JsAstAssignmentPattern::Object { .. } | JsAstAssignmentPattern::Array(_) => {
                let value = self.right.execute(js_interpreter);
                self.left.execute(value.clone(), js_interpreter);
                return value;
            },
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(Copy, Clone, PartialEq)]
pub enum DeclType {
    Var,
    Let,
    Const,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstDeclaration {
    #[allow(dead_code)] pub decl_type: DeclType, //TODO: use, and remove dead code attribute
    pub variable: Option<JsAstIdentifier>,
    pub assignment: Option<JsAstAssign>,
}
impl JsAstDeclaration {
    fn execute(&self, js_interpreter: &mut JsInterpreter) {
        if self.variable.is_some() {
            js_interpreter.set_reference(JsReference::Variable(self.variable.as_ref().unwrap().name.clone()), JsValue::Undefined);
        } else if self.assignment.is_some() {
            self.assignment.as_ref().unwrap().execute(js_interpreter);
        } else {
            panic!("invalid state");
        }
    }

    fn execute_for_reference(&self) -> JsReference {
        return if self.variable.is_some() {
            JsReference::Variable(self.variable.as_ref().unwrap().name.clone())
        } else if self.assignment.is_some() {
            todo!(); //TODO: I think is this not valid, return an error
        } else {
            panic!("invalid state");
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsBinOp {
    Plus,
    Minus,
    Times,
    Divide,
    PropertyAccess,
    Equals,
    EqualsStrict,
    NotEquals,
    NotEqualsStrict,
    LogicalAnd,
    LogicalOr,
    BitWiseOr,
    BitWiseXor,
    BitWiseAnd,
    Comma,
    LeftShift,
    RightShift,
    UnsignedRightShift,
    Bigger,
    Smaller,
    In,
    Remainder,
    BiggerOrEqual,
    SmallerOrEqual,
    NullishCoalescing,
    InstanceOf,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsUnOp {
    Plus,
    Minus,
    Not,
    BitWiseNot,
    PostfixIncrement,
    PostfixDecrement,
    PrefixIncrement,
    PrefixDecrement,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstUnOp {
    pub op: JsUnOp,
    pub operand: Rc<JsAstExpression>,
}
impl JsAstUnOp {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        match self.op {
            JsUnOp::Plus => {
                let operand = self.operand.execute(js_interpreter);
                match operand {
                    JsValue::Number(number) => return JsValue::Number(number),
                    _ => { todo!() }, //TODO: most of the others are not valid, implement errors
                }
            },
            JsUnOp::Minus => {
                let operand = self.operand.execute(js_interpreter);
                match operand {
                    JsValue::Number(number) => return JsValue::Number(-number),
                    _ => { todo!() }, //TODO: most of the others are not valid, implement errors
                }
            },
            JsUnOp::Not => {
                let operand = self.operand.execute(js_interpreter);
                return JsValue::Boolean(!operand.is_thruty());
            }
            JsUnOp::BitWiseNot => {
                let operand = self.operand.execute(js_interpreter);
                match operand {
                    JsValue::Number(number) => return JsValue::Number(!(number as i32) as f64),
                    _ => { todo!() }, //TODO: at least doing this on a string also seems to be defined, we need to fix that
                }
            }
            JsUnOp::PostfixIncrement => return self.update_number(js_interpreter, 1.0, false),
            JsUnOp::PostfixDecrement => return self.update_number(js_interpreter, -1.0, false),
            JsUnOp::PrefixIncrement => return self.update_number(js_interpreter, 1.0, true),
            JsUnOp::PrefixDecrement => return self.update_number(js_interpreter, -1.0, true),
        }
    }

    fn update_number(&self, js_interpreter: &mut JsInterpreter, delta: f64, return_new_value: bool) -> JsValue {
        let operand_reference = self.operand.execute_for_reference(js_interpreter);
        match operand_reference {
            Some(reference) => {
                let target = js_interpreter.get_by_reference(&reference);
                match target {
                    Some(value) => {
                        match value {
                            JsValue::Number(num) => {
                                let original = *num;
                                *num += delta;
                                return JsValue::Number(if return_new_value { *num } else { original });
                            },
                            _ => {
                                todo!(); //TODO: some kind of error
                            }
                        }
                    }
                    None => todo!(), //TODO: some kind of error
                }
            },
            None => {
                todo!(); //TODO: this should become an error, you are trying to increment something that does not resolve to an address
            },
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstFunctionParameter {
    pub pattern: Rc<JsAstAssignmentPattern>,
    pub default: Option<Rc<JsAstExpression>>,
    pub rest: bool,
}
impl JsAstFunctionParameter {
    fn execute(&self) -> JsFunctionParameter {
        return JsFunctionParameter { pattern: self.pattern.clone(), default: self.default.clone(), rest: self.rest };
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(Clone)]
pub struct JsAstIdentifier {
    pub name: String,
}
impl JsAstIdentifier {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {

        match js_interpreter.get_by_reference(&JsReference::Variable(self.name.clone())) {
            Some(value) => return value.clone(),
            None => {
                js_interpreter.set_error(JsError::ReferenceError);
                script::log_js_error(format!("variable not found: {}", self.name).as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                             //      from setting it (so we can also show stack etc.)
                //TODO: errors like these should throw an exception (ReferenceError in this case) instead of returning undefined
                return JsValue::Undefined;
            },
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstExpression {
    BinOp(JsAstBinOp),
    UnaryOp(JsAstUnOp),
    Ternary(JsAstTernary),
    NumericLiteral(f64),
    StringLiteral(String),
    BooleanLiteral(bool),
    FunctionCall(JsAstFunctionCall),
    Identifier(JsAstIdentifier),
    ObjectLiteral(JsAstObjectLiteral),
    ArrayLiteral(JsAstArrayLiteral),
    Assignment(JsAstAssign),
    FunctionExpression(JsAstFunctionExpression),
    RegexLiteral(JsAstRegexLiteral),
    ObjectCreation(JsAstObjectCreation),
    TypeOf(JsAstTypeOf),
    Delete(JsAstDelete),
    Void(JsAstVoid),
    OptionalChain(JsAstOptionalChain),
}
impl JsAstExpression {
    pub fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        match self {
            JsAstExpression::BinOp(binop) => { return binop.execute(js_interpreter); },
            JsAstExpression::UnaryOp(unop) => { return unop.execute(js_interpreter); },
            JsAstExpression::Ternary(ternary) => { return ternary.execute(js_interpreter); }
            JsAstExpression::Identifier(variable) => { return variable.execute(js_interpreter); },
            JsAstExpression::ObjectLiteral(obj) => { return obj.execute(js_interpreter); },
            JsAstExpression::ArrayLiteral(array) => { return array.execute(js_interpreter); },
            JsAstExpression::FunctionExpression(js_ast_function_expression) => { return js_ast_function_expression.execute(js_interpreter); },
            JsAstExpression::RegexLiteral(regex_literal) => { return regex_literal.execute(); },
            JsAstExpression::ObjectCreation(object_construction) => { return object_construction.execute(); },
            JsAstExpression::BooleanLiteral(boolean_value) => { return JsValue::Boolean(*boolean_value); },
            JsAstExpression::StringLiteral(string_literal) => { return JsValue::String(string_literal.clone()); },
            JsAstExpression::TypeOf(type_of) => { return type_of.execute(js_interpreter); },
            JsAstExpression::Void(void) => { return void.execute(js_interpreter); },
            JsAstExpression::OptionalChain(optional_chain) => { return optional_chain.execute(js_interpreter); },
            JsAstExpression::Delete(delete) => { return delete.execute(js_interpreter); },
            JsAstExpression::FunctionCall(function_call) => { return function_call.execute(js_interpreter) },
            JsAstExpression::NumericLiteral(value) => { return JsValue::Number(*value) },
            JsAstExpression::Assignment(js_ast_assign) => { return js_ast_assign.execute(js_interpreter); },
        }
    }

    fn execute_for_reference(&self, js_interpreter: &mut JsInterpreter) -> Option<JsReference> {
        match self {
            JsAstExpression::Identifier(ident) => {
                return Some(JsReference::Variable(ident.name.clone()));
            },
            JsAstExpression::BinOp(binop) => {
                match binop.op {
                    JsBinOp::PropertyAccess => {
                        let left_value = binop.left.execute(js_interpreter);

                        let property = if binop.is_dot_property_access {
                            match binop.right.as_ref() {
                                // when the right hand side of our accessor is an identifier, we don't execute, but just take its name as a string
                                // this is because a.b is equivalent to a["b"]
                                JsAstExpression::Identifier(ident) => { JsValue::String(ident.name.clone()) }
                                _ => { binop.right.execute(js_interpreter) }
                            }
                        } else {
                            binop.right.execute(js_interpreter)
                        };

                        match left_value {
                            JsValue::Address(left_address) => {
                                match property {
                                    JsValue::Number(index) => {
                                        return match js_interpreter.get_from_heap(left_address) {
                                            JsHeapObject::Object(_) => Some(JsReference::Property { object_address: left_address, member: property.to_js_string() }),
                                            JsHeapObject::Array(_) => Some(JsReference::Index { object_address: left_address, index: index as usize }),
                                        }
                                    },
                                    JsValue::String(_) | JsValue::Boolean(_) | JsValue::Undefined => {
                                        return Some(JsReference::Property { object_address: left_address, member: property.to_js_string() })
                                    },
                                    _ => {
                                        todo!(); //TODO: most of these should be an error or None, but maybe some are valid?
                                    }
                                }
                            },
                            JsValue::Undefined => {
                                script::log_js_error("Can't access property of undefined"); //TODO: this should include a line number (we need to build that generically)
                                //TODO: we should stop evaluating on these kind of errors, so we should probably return a result or something
                                return None;
                            },
                            _ => {
                                todo!();
                            }
                        }
                    },
                    _ => { return None; }
                }
            },
            _ => { return None; }
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstFunctionCallArgument {
    Normal(JsAstExpression),
    Spread(JsAstExpression),
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstFunctionCall {
    pub function_expression: Rc<JsAstExpression>,
    pub arguments: Vec<JsAstFunctionCallArgument>,
}
impl JsAstFunctionCall {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let function = self.function_expression.execute(js_interpreter);
        return call_value(function, &self.arguments, js_interpreter);
    }
}


pub fn call_value(function: JsValue, arguments: &Vec<JsAstFunctionCallArgument>, js_interpreter: &mut JsInterpreter) -> JsValue {
    match function {
        JsValue::Address(address) => {
            match js_interpreter.get_from_heap(address) {
                JsHeapObject::Object(js_object) => {
                    if js_object.callable.is_none() {
                        js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                        script::log_js_error(format!("object is not a function").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                            //      from setting it (so we can also show stack etc.)
                        return JsValue::Undefined;
                    }
                },
                JsHeapObject::Array(_) => {
                    js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                    script::log_js_error(format!("object is not a function").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                        //      from setting it (so we can also show stack etc.)
                    return JsValue::Undefined;
                },
            };

            let is_builtin = js_interpreter.get_callable_from_heap(address).builtin.is_some();
            if is_builtin {
                match js_interpreter.get_callable_from_heap(address).builtin.as_ref().unwrap() {
                    JsBuiltinFunction::ConsoleLog => {
                        let to_log = evaluate_arguments(arguments, js_interpreter);

                        let string_to_log = to_log.into_iter().map(|arg| arg.to_js_string()).collect::<Vec<_>>().join(" ");
                        script::print_js_output(string_to_log.as_str());
                        return JsValue::Undefined;
                    },
                    #[cfg(test)] JsBuiltinFunction::TesterExport => {
                        let mut arg_data = evaluate_arguments(arguments, js_interpreter);
                        if arg_data.len() != 1 {
                            js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
                            script::log_js_error(format!("Incorrect number of arguments").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                                     //      from setting it (so we can also show stack etc.)
                            return JsValue::Undefined;
                        }

                        js_interpreter.export_test_data(arg_data.remove(0));
                        return JsValue::Undefined;
                    }
                }

            } else {
                let argument_values = evaluate_arguments(arguments, js_interpreter);
                let function = js_interpreter.get_callable_from_heap(address);
                let script = function.script.as_ref().unwrap().clone();
                let parameters = function.parameters.clone();
                js_interpreter.call_function(&script, &parameters, argument_values);

                let return_value = js_interpreter.return_value.clone();
                js_interpreter.return_value = None;

                if return_value.is_some() {
                    return return_value.unwrap();
                }
                return JsValue::Undefined;
            }
        },
        _ => {
            js_interpreter.set_error(JsError::TypeError); //TODO: eventually we should actually throw this error
            script::log_js_error(format!("object is not a function").as_str()); //TODO: eventually we want to trigger the logging of the error
                                                                                //      from setting it (so we can also show stack etc.)
            return JsValue::Undefined;
        },
    }
}


fn evaluate_arguments(arguments: &Vec<JsAstFunctionCallArgument>, js_interpreter: &mut JsInterpreter) -> Vec<JsValue> {
    let mut argument_values = Vec::new();

    for argument_ast in arguments {
        match argument_ast {
            JsAstFunctionCallArgument::Normal(js_ast_expression) => argument_values.push(js_ast_expression.execute(js_interpreter)),
            JsAstFunctionCallArgument::Spread(js_ast_expression) => {
                let value_to_spread = js_ast_expression.execute(js_interpreter);
                spread_iterable_into(value_to_spread, &mut argument_values, js_interpreter);
            },
        }
    }

    return argument_values;
}


fn spread_iterable_into(value_to_spread: JsValue, target: &mut Vec<JsValue>, js_interpreter: &mut JsInterpreter) {
    match value_to_spread {
        JsValue::Address(iterable_address) => {
            let object = js_interpreter.get_from_heap(iterable_address);
            match object {
                JsHeapObject::Object(_) => {
                    js_interpreter.set_error(JsError::TypeError);
                    script::log_js_error("Object is not iterable");
                },
                JsHeapObject::Array(js_array) => {
                    for item in &js_array.elements {
                        target.push(item.clone());
                    }
                },
            }
        },
        JsValue::String(s) => {
            for c in s.chars() {
                target.push(JsValue::String(c.to_string()));
            }
        },
        _ => {
            js_interpreter.set_error(JsError::TypeError);
            script::log_js_error(&(value_to_spread.to_js_string() + " is not iterable"));
        },
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstObjectLiteralMember {
    Property(JsAstExpression, JsAstExpression),
    Spread(JsAstExpression),
    Getter(JsAstExpression, JsAstFunctionExpression),
    #[allow(dead_code)] Setter(JsAstExpression, JsAstFunctionExpression), //TODO: remove dead code attribute when setters are implemented
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstObjectLiteral {
    pub members: Vec<JsAstObjectLiteralMember>,
}
impl JsAstObjectLiteral {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let mut members = HashMap::new();

        for member in self.members.iter() {
            match member {
                JsAstObjectLiteralMember::Property(key_ast, value_ast) => {
                    match key_ast.execute(js_interpreter) {
                        val @ (JsValue::String(_) | JsValue::Number(_)) => {
                            members.insert(val.to_js_string(), JsPropertyValue::Data(value_ast.execute(js_interpreter)));
                        },
                        _ => {
                            todo!(); //TODO: this should be an error
                        }
                    }
                },
                JsAstObjectLiteralMember::Getter(key_ast, function_ast) => {
                    match key_ast.execute(js_interpreter) {
                        val @ (JsValue::String(_) | JsValue::Number(_)) => {
                            let key = val.to_js_string();
                            if members.contains_key(&key) {
                                todo!(); //TODO: set on existing accessor member
                            } else {
                                let function_address = match function_ast.execute(js_interpreter) {
                                    JsValue::Address(function_address) => {
                                        function_address
                                    },
                                    _ => unreachable!(),
                                };
                                members.insert(key, JsPropertyValue::Accessor { getter: Some(function_address), setter: None } );
                            }
                        },
                        _ => {
                            todo!(); //TODO: this should be an error
                        }
                    }
                },
                JsAstObjectLiteralMember::Setter(_, _) => {
                    todo!(); //TODO: implement
                },
                JsAstObjectLiteralMember::Spread(source_ast) => {
                    match source_ast.execute(js_interpreter) {
                        JsValue::Address(address) => {
                            match js_interpreter.get_from_heap(address) {
                                JsHeapObject::Object(source) => {
                                    for (name, value) in source.members.iter() {
                                        members.insert(name.clone(), value.clone());
                                    }
                                },
                                JsHeapObject::Array(source) => {
                                    for (index, value) in source.elements.iter().enumerate() {
                                        members.insert(index.to_string(), JsPropertyValue::Data(value.clone()));
                                    }
                                },
                            }
                        },
                        _ => {},
                    }
                },
            }
        }

        let address = js_interpreter.add_new_heap_item(JsHeapObject::Object(JsObject { members, callable: None }));
        return JsValue::Address(address);
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstArrayLiteralMember {
    Normal(JsAstExpression),
    Spread(JsAstExpression),
    Hole,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstArrayLiteral {
    pub elements: Vec<JsAstArrayLiteralMember>,
}
impl JsAstArrayLiteral {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let mut elements = Vec::new();

        for value_ast in self.elements.iter() {
            match value_ast {
                JsAstArrayLiteralMember::Normal(js_ast_expression) => {
                    let value = js_ast_expression.execute(js_interpreter);
                    elements.push(value);
                },
                JsAstArrayLiteralMember::Spread(js_ast_expression) => {
                    let value_to_spread = js_ast_expression.execute(js_interpreter);
                    spread_iterable_into(value_to_spread, &mut elements, js_interpreter);
                },
                JsAstArrayLiteralMember::Hole => {
                    //TODO: runtime, we don't support holes yet, so for now we insert undefined
                    elements.push(JsValue::Undefined);
                }
            }
        }

        let address = js_interpreter.add_new_heap_item(JsHeapObject::Array(JsArray { elements: elements }));
        return JsValue::Address(address);
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstRegexLiteral {
    #[allow(unused)] pub regex: String, //TODO: remove unused when implemented
}
impl JsAstRegexLiteral {
    fn execute(&self) -> JsValue {
        script::log_js_warning("Literal Regexes are not yet supported in javascript");
        return JsValue::Undefined;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstObjectCreation {
    #[allow(unused)] pub constructor: JsAstFunctionCall, //TODO: remove unused when implemented
}
impl JsAstObjectCreation {
    fn execute(&self) -> JsValue {

        //TODO: we need to call the constructor function, but also do some extra work like instantiating an object etc.

        script::log_js_warning("Object creation is not yet supported in javascript");
        return JsValue::Undefined;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstTypeOf {
    pub expression: Rc<JsAstExpression>,
}
impl JsAstTypeOf {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let value = self.expression.execute(js_interpreter);

        return match &value {
            JsValue::Number(_) => JsValue::String(String::from("number")),
            JsValue::String(_) => JsValue::String(String::from("string")),
            JsValue::Boolean(_) => JsValue::String(String::from("boolean")),
            JsValue::Address(address) => {
                match js_interpreter.get_from_heap(*address) {
                    JsHeapObject::Object(js_object) => {
                        if js_object.callable.is_some() {
                            JsValue::String(String::from("function"))
                        } else {
                            JsValue::String(String::from("object"))
                        }
                    },
                    JsHeapObject::Array(_) => JsValue::String(String::from("object")),
                }

            }
            JsValue::Undefined => JsValue::String(String::from("undefined")),
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstVoid {
    pub expression: Rc<JsAstExpression>,
}
impl JsAstVoid {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let _ = self.expression.execute(js_interpreter);
        return JsValue::Undefined;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstOptionalChain {
    pub base: Rc<JsAstExpression>,
    pub links: Vec<JsAstChainLink>,
}
impl JsAstOptionalChain {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let mut value = self.base.execute(js_interpreter);

        for link in &self.links {
            if link.optional && matches!(value, JsValue::Undefined) {
                return JsValue::Undefined;
            }

            value = match &link.kind {
                JsAstChainLinkKind::Property(property_expression) => {
                    let property = property_expression.execute(js_interpreter);
                    access_property(value, property, js_interpreter)
                },
                JsAstChainLinkKind::Call(arguments) => {
                    call_value(value, arguments, js_interpreter)
                },
            };
        }

        return value;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstChainLink {
    pub optional: bool,
    pub kind: JsAstChainLinkKind,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum JsAstChainLinkKind {
    Property(JsAstExpression),
    Call(Vec<JsAstFunctionCallArgument>),
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstDelete {
    pub expression: Rc<JsAstExpression>,
}
impl JsAstDelete {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> JsValue {
        let member_reference = self.expression.execute_for_reference(js_interpreter);

        if member_reference.is_some() {
            match member_reference.unwrap() {
                JsReference::Variable(_) => {
                    //This is defined to not have any effect
                    return JsValue::Boolean(true);
                },
                JsReference::Property { object_address, member } => {
                    let object = js_interpreter.get_from_heap_mut(object_address);

                    match object {
                        JsHeapObject::Object(js_object) => {
                            js_object.members.remove(&member);
                        },
                        JsHeapObject::Array(_js_array) => {
                            todo!(); //TODO: some kind of error
                        },
                    }
                    return JsValue::Boolean(true);
                },
                JsReference::Index { object_address, index: _ } => {
                    let object = js_interpreter.get_from_heap_mut(object_address);

                    match object {
                        JsHeapObject::Object(_js_object) => {
                            todo!(); //TODO: some kind of error
                        },
                        JsHeapObject::Array(_js_array) => {
                            todo!(); //TODO: implement, there is some complexity here, because this should remove the item, but keep the array size and
                                     //      indexing, adding a "hole"
                        },
                    }
                },
            }
        } else {
            todo!(); //TODO: some kind of error (reference error or something like that)
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct JsAstThrow {
    pub expression: Rc<JsAstExpression>,
}
impl JsAstThrow {
    fn execute(&self, js_interpreter: &mut JsInterpreter) -> bool {
        let _ = self.expression.execute(js_interpreter);

        script::log_js_warning("Exceptions in javascript are not yet supported");
        return false
    }
}
