use crate::devtools;

pub mod js_ast;
pub mod js_interpreter;
pub mod js_parser;
pub mod js_values;

#[cfg(test)] mod tests;


pub fn log_js_error(error: &str) {
    devtools::log(devtools::DevToolLogCategory::Javascript, devtools::DevToolLogLevel::Error, error.to_owned());
}


pub fn log_js_warning(warning: &str) {
    devtools::log(devtools::DevToolLogCategory::Javascript, devtools::DevToolLogLevel::Warning, warning.to_owned());
}


pub fn print_js_output(text: &str) {
    devtools::log(devtools::DevToolLogCategory::Javascript, devtools::DevToolLogLevel::Info, text.to_owned());
}
