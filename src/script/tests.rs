use crate::network::url::Url;

use super::js_interpreter::JsInterpreter;
use super::js_parser;
use super::js_parser::js_lexer;
use super::js_values::JsValue;


fn js_values_are_equal(one: &JsValue, two: &JsValue) -> bool {
    //we implement this method standalone, rather than via the PartialEq trait, since we use Rc for function objects.
    //TODO: we might still want this method implemented on the actual objects, but for function not with a derive, but an explicit impl

    match one {
        JsValue::Number(num_one) => {
            match two {
                JsValue::Number(num_two) => { return num_one == num_two },
                _ => { return false; }
            }
        },
        JsValue::String(str_one) => {
            match two {
                JsValue::String(str_two) => { return str_one == str_two },
                _ => { return false; }
            }
        },
        JsValue::Boolean(value_one) => {
            match two {
                JsValue::Boolean(value_two) => { return value_one == value_two },
                _ => { return false; }
            }
        },
        JsValue::Undefined => {
            match two {
                JsValue::Undefined => { return true },
                _ => { return false; }
            }
        },
        JsValue::Address(_) => todo!(),
    }
}


fn assert_js(code: &str, expected: JsValue) {
    let tokens = js_lexer::lex_js(code, 1, 1);
    let script = js_parser::parse_js(&tokens, &Url::empty());

    let mut interpreter = JsInterpreter::new();
    interpreter.run_script(&script);

    assert!(js_values_are_equal(&interpreter.get_last_exported_test_data(), &expected));
}

#[test]
fn test_basic_assignment_and_export() {
    assert_js("x = 3; tester.export(x + 4);", JsValue::Number(7.0));
}

#[test]
fn test_binop_associativity() {
    assert_js("x = 12 / 3 * 2; tester.export(x);", JsValue::Number(8.0));
}

#[test]
fn test_literal_object_notation() {
    assert_js(r#"
x = {"a": 4, "b": 2};
x.a = x.a + 1;
x.c = 5;
tester.export(x.a + x.b + x.c);"#,
    JsValue::Number(12.0));
}

#[test]
fn test_literal_object_notation_trailing_comma() {
    assert_js(r#"
x = {"a": 4, "b": 2, };
x.a = x.a + 1;
x.c = 5;
tester.export(x.a + x.b + x.c);"#,
    JsValue::Number(12.0));
}

#[test]
fn test_basic_function_call() {
    assert_js(r#"
function mult(p1, p2) {
    return p1 * p2;
};

x = mult(2, 3);
tester.export(x);"#,
    JsValue::Number(6.0));
}

#[test]
fn test_basic_function_call_no_args() {
    assert_js(r#"
function get() {
    return 150;
};
x = get();
tester.export(x);"#,
    JsValue::Number(150.0));
}

#[test]
fn test_string_with_escape() {
    assert_js(r#"
x = "test \" test";
tester.export(x);"#,
    JsValue::String(String::from("test \" test")));
}

#[test]
fn test_not_parsing_comments() {
    assert_js(r#"
x = 1;
// x = 2;
/* x = 3;
    this is extra text */
tester.export(x);"#,
    JsValue::Number(1.0));
}

#[test]
fn test_double_slash_in_string_is_not_a_comment() {
    assert_js(r#"x = "https://www.reddit.com"; tester.export(x);"#, JsValue::String("https://www.reddit.com".to_owned()));
}

#[test]
fn test_escaping_the_escape_char() {
    assert_js(r#"
        x = "\\";
        y = "\\";
        tester.export(y); "#,
    JsValue::String(String::from("\\")));
}

// TODO: fix by getting length of object and asserting that
// #[test]
// fn test_create_empty_object() {
//     assert_js(r#" x1 = {}; tester.export(x1); "#, JsValue::Object(JsObject {members: HashMap::new(), callable: None}));
// }

#[test]
fn test_empty_statement_in_front() {
    assert_js(r#"; var x=1;
        tester.export(x);"#,
    JsValue::Number(1.0));
}

#[test]
fn test_basic_if_statement() {
    assert_js(r#" f = 1; b = 0;
        if (f == 1) {
            b = b + 1;
        }
        if (f == 2) {
            b = b + 4;
        } else {
            b = b + 7;
        }
        tester.export(b); "#,
    JsValue::Number(8.0));
}

#[test]
fn test_negative_number() {
    assert_js(r#"var x = -3;
        x = x + 5;
        tester.export(x);"#,
    JsValue::Number(2.0));
}

#[test]
fn test_index_operator_for_object_properties() {
    assert_js(r#"var x = { "item": "value", "other": 3}; tester.export(x["item"]);"#,
    JsValue::String(String::from("value")));
}

#[test]
fn test_array() {
    assert_js(r#"var x = [1, 2]; tester.export(x[1]);"#, JsValue::Number(2.0));
}

#[test]
fn test_muti_dimensional_array() {
    assert_js(r#"var x = [[1, 5], [2, 3]]; tester.export(x[1][1]);"#, JsValue::Number(3.0));
}

#[test]
fn test_new_object_with_newlines() {
    assert_js(r#"var data = {
            a: 1,
            b: 2
        }; tester.export(data.b);"#,
    JsValue::Number(2.0));
}

#[test]
fn test_anonymous_function() {
    assert_js(r#"(function (w) { tester.export(w); })(13);"#, JsValue::Number(13.0));
}

#[test]
fn test_comma_operator() {
     assert_js(r#"var x = (1, 2, 5); tester.export(x);"#, JsValue::Number(5.0));
}

#[test]
fn test_ternary_true() {
    assert_js(r#"var n = 4; tester.export(n == 4 ? 1 : 2);"#, JsValue::Number(1.0));
}

#[test]
fn test_ternary_false() {
    assert_js(r#"var n = 4; tester.export(n == 3 ? 1 : 2);"#, JsValue::Number(2.0));
}

#[test]
fn test_ternary() {
    assert_js(r#"var n = 4; tester.export(n == 3 ? 1 : 2);"#, JsValue::Number(2.0));
}

#[test]
fn test_while() {
    assert_js(r#"
a = 1; b = 1;
while (a == 1) {
    tester.export(b);
    if (b == 5) {
        a = 2;
    };
    b = b + 1;
}"#,
    JsValue::Number(5.0));
}

#[test]
fn test_not_operator() {
    assert_js(r#"var n = 4; tester.export(!(n == 3));"#, JsValue::Boolean(true));
}

#[test]
fn test_literal_bool() {
    assert_js(r#"var n = false;
        if (!n) {
            tester.export("A");
        } else {
            tester.export("B");
        }"#,
    JsValue::String("A".to_owned()));
}

#[test]
fn test_empty_anonymous_function_expression() {
    let code = r#"var log = function() {};"#;

    let tokens = js_lexer::lex_js(code, 1, 1);
    let script = js_parser::parse_js(&tokens, &Url::empty());
    let mut interpreter = JsInterpreter::new();
    interpreter.run_script(&script);

    //Note: no assert, this just checks for not crashing
    //TODO: when we have enough of js implemented, this could assert some property of the created anonymous function
}

#[test]
fn test_functions_are_also_just_objects() {
    assert_js(r#"
var func = function() {};
func.x = 3;
tester.export(func.x);"#,
    JsValue::Number(3.0));
}

#[test]
fn test_bitshift() {
    assert_js(r#"
a = 5; // 000000000000000101
b = 2;
tester.export(a << b);"#,
    JsValue::Number(20.0));
}

#[test]
fn test_hexadecimal() {
    assert_js(r#"
let hexNumber = 0x1A - 3;
tester.export(hexNumber);"#,
    JsValue::Number(23.0));
}

#[test]
fn test_compound_assign_add() {
    assert_js(r#"
let x = 6;
x += 4;
tester.export(x);"#,
    JsValue::Number(10.0));
}

#[test]
fn test_automatically_new_statement_after_if_content_block() {
    assert_js(r#"
var x = 3;
if (x > 4) {
    x += 1;
} (function() {
    tester.export(x);
}());"#,
    JsValue::Number(3.0));
}

#[test]
fn multiple_var_decl_with_newline() {
    assert_js(r#"
var x = 1,
    y = 2;
tester.export(x + y);"#,
    JsValue::Number(3.0));
}

#[test]
fn for_loop_adding_variable() {
    assert_js(r#"
var nn = 1;
for (var i = 0; i < 4; i++) {
    nn = nn + i;
}
tester.export(nn);"#,
    JsValue::Number(7.0));
}

#[test]
fn arrays_with_computed_index_as_lvalue() {
    assert_js(r#"var x = [1,2,3];
x[1 + 1] = 4;
tester.export(x[2]);"#,
    JsValue::Number(4.0));
}

#[test]
fn allow_empty_else_block_with_newlines_in_it() {
    assert_js(r#"var x = true;
if (x) {
    tester.export(1);
} else {

}"#,
    JsValue::Number(1.0));
}

#[test]
fn strict_equals() {
    assert_js(r#"
const num = 0;
const str = "0";
var x = 0;

if (num === num) { x += 1; }
if (str === str) { x += 2; }
if (num === str) { x += 4; }
tester.export(x);"#,
    JsValue::Number(3.0));
}

#[test]
fn basic_in_operator() {
    assert_js(r#"var obj = {"a": 3, "b": 2}; tester.export("a" in obj);"#, JsValue::Boolean(true));
}

#[test]
fn for_in() {
    assert_js(r#"var x = {"a": 1, "b": 2, "c": 3}; var y = 12;
for (var n in x) {
    y += x[n];
}
tester.export(y);"#,
    JsValue::Number(18.0));
}

#[test]
fn add_strings() {
    assert_js(r#"a = "Hello "; b = "world"; tester.export(a + b);"#, JsValue::String("Hello world".to_owned()));
}

#[test]
fn test_modulus() {
    assert_js(r#"tester.export(15 % 7);"#, JsValue::Number(1.0));
}

#[test]
fn reference_assign() {
    assert_js(r#"
x = {"a": 3};
x.a = x.a + 2;
tester.export(x.a);
"#,
    JsValue::Number(5.0));
}

#[test]
fn greater_or_equal() {
    assert_js(r#"a = 0; x = 4; if (x >= 3) { a++; } if (x >= 7) { a = a + 5; } tester.export(a); "#, JsValue::Number(1.0));
}

#[test]
fn else_if() {
    assert_js(r#"a = 5; if (a == 2) { tester.export(1); } else if (a == 5) { tester.export(2); } else { tester.export(3) }"#, JsValue::Number(2.0));
}

#[test]
fn basic_object_destructuring() {
    assert_js(r#"x = {a: 1, b: 2}; var {a: d, b: f} = x; tester.export(d + f);"#, JsValue::Number(3.0));
}

#[test]
fn declaration_with_one_assignment() {
    assert_js(r#"var aa, bb = 7; aa = 5; tester.export(2*aa + bb);"#, JsValue::Number(17.0));
}

#[test]
fn array_destructuring() {
    assert_js(r#"var aa = [5,7]; [b, c] = aa; tester.export(2*b + c);"#, JsValue::Number(17.0));
}

#[test]
fn not_equal() {
    assert_js(r#"var a = 3; tester.export(10); if (a != 4) { tester.export(2); }"#, JsValue::Number(2.0));
}

#[test]
fn object_loop_sum() {
    assert_js(r#"var x = {bla: 3, piep: 7}; var sum = 0; for (y in x) { sum += x[y]; } tester.export(sum);"#, JsValue::Number(10.0));
}

#[test]
fn return_without_value() {
    assert_js(r#"function a(state) { tester.export(1); if (state == 1) { return; } tester.export(3); } a(1);"#, JsValue::Number(1.0));
}

#[test]
fn assign_non_anonymous_function() {
    assert_js(r#"
function make_add(number) {
    return function add(a, b) { return a + b; };
}
const add = make_add(2);
tester.export(add(3, 4));
"#,
    JsValue::Number(7.0));
}

#[test]
fn number_with_expontent() {
    assert_js(r#"tester.export(1e8 / 1e7);"#, JsValue::Number(10.0));
}

#[test]
fn float_value() {
    assert_js(r#"tester.export(1.3 + 1.8);"#, JsValue::Number(3.1));
}

#[test]
fn in_operator_inside_for_loop_body() {
    assert_js(r#"a = {r: 1, f: 2}; b = {d: 4, e: 5, f: 6}; for (var id in a) { if (id in b) { tester.export(id); } }"#, JsValue::String("f".to_owned()));
}

#[test]
fn return_inside_try() {
    assert_js(r#"function a() { try { return 1; } catch {} return 2; } tester.export(a());"#, JsValue::Number(1.0));
}

#[test]
fn object_literal_method_shorthand() {
    assert_js(r#"const obj = { something(num) { return num + 2; } }; tester.export(obj.something(12));"#, JsValue::Number(14.0));
}

#[test]
fn automatic_semicolon_insertion_at_newlines() {
    assert_js(r#"
var x = 1
var y = 2
x = x + y
tester.export(x * 10 + y)"#,
    JsValue::Number(32.0));
}

#[test]
fn logical_and_short_circuits() {
    assert_js(r#"function f() { tester.export(1); return 5; } tester.export(0); var r = false && f();"#, JsValue::Number(0.0));
}

#[test]
fn line_comment_at_end_of_input_without_newline() {
    assert_js("tester.export(1);\n// comment", JsValue::Number(1.0));
}

#[test]
fn unterminated_block_comment_at_end_of_input() {
    assert_js("tester.export(1);/* comment", JsValue::Number(1.0));
}

#[test]
fn void_binds_tighter_than_ternary() {
    assert_js("tester.export(void 0 ? 1 : 2);", JsValue::Number(2.0));
}

#[test]
fn arrow_function_single_parameter_with_block_body() {
    assert_js("var double = x => { return x * 2; }; tester.export(double(3));", JsValue::Number(6.0));
}

#[test]
fn arrow_function_single_parameter_with_expression_body() {
    assert_js("var double = x => x * 2; tester.export(double(3));", JsValue::Number(6.0));
}

#[test]
fn arrow_function_no_parameters() {
    assert_js("var five = () => { return 5; }; tester.export(five());", JsValue::Number(5.0));
}

#[test]
fn function_default_parameter() {
    assert_js("function add(a, b = 3) { return a + b; } tester.export(add(1) * 10 + add(3, 5));", JsValue::Number(48.0));
}

#[test]
fn optional_chaining() {
    assert_js("var a = {b: {c: 4}}; var n = undefined; tester.export(n?.b.c === undefined ? a?.b.c : 0);", JsValue::Number(4.0));
}

#[test]
fn test_double_slash_in_template_literal_is_not_a_comment() {
    assert_js(r#"x = `https://www.reddit.com`; tester.export(x);"#, JsValue::String("https://www.reddit.com".to_owned()));
}

#[test]
fn tagged_template_literal() {
    assert_js(r#"function tag(strings) { return strings[0] + "!"; } tester.export(tag`a template`);"#, JsValue::String("a template!".to_owned()));
}

#[test]
fn object_destructuring_in_function_parameter() {
    assert_js(r#"function f({a: d, b: e}) { return d + e; } tester.export(f({a: 1, b: 2}));"#, JsValue::Number(3.0));
}

#[test]
fn assignment_evaluates_target_before_value() {
    assert_js(r#"
function target() { tester.export("target"); return 0; }
function value() { tester.export("value"); return 5; }
var a = [1];
a[target()] = value();"#,
    JsValue::String("value".to_owned()));
}

#[test]
fn if_without_braces() {
    assert_js(r#"function f(a) { if (a) return 1; return 2; } tester.export(f(true) * 10 + f(false));"#, JsValue::Number(12.0));
}

#[test]
fn test_bitwise_not_operator() {
    assert_js(r#"var n = 5; tester.export(~n + ~~-3);"#, JsValue::Number(-9.0));
}

#[test]
fn test_quote_in_regex_does_not_start_a_string() {
    assert_js(r#"x = /"/; tester.export("//");"#, JsValue::String("//".to_owned()));
}

#[test]
fn test_number_literal_with_leading_or_trailing_dot() {
    assert_js(r#"tester.export(1. + .5);"#, JsValue::Number(1.5));
}

#[test]
fn test_number_with_signed_exponent() {
    assert_js(r#"tester.export(8e-5 + 1e+2);"#, JsValue::Number(8e-5 + 1e+2));
}

#[test]
fn test_object_literal_with_numeric_keys() {
    assert_js(r#"var m = {3144: function(e) { return e + 1; }, 7: 2}; tester.export(m["3144"](m[7]));"#, JsValue::Number(3.0));
}

#[test]
fn test_spread_in_call_arguments() {
    assert_js(r#"function f(a, b, c) { return a + b * c; } var args = [2, 3]; tester.export(f(1, ...args));"#, JsValue::Number(7.0));
}

#[test]
fn test_rest_parameter() {
    assert_js(r#"function f(a, ...t) { return a + t[0] * t[1]; } tester.export(f(1, 2, 3));"#, JsValue::Number(7.0));
}

#[test]
fn test_nullish_coalescing() {
    assert_js(r#"var a; tester.export((a ?? 1) + (2 ?? 5) * 10);"#, JsValue::Number(21.0));
}

#[test]
fn test_for_loop_with_empty_init_and_step() {
    assert_js(r#"var n = 0; for (; n < 3;) { n = n + 1; } tester.export(n);"#, JsValue::Number(3.0));
}

#[test]
fn test_for_of_loop_over_array() {
    assert_js(r#"var s = 0; for (let x of [1, 2, 3]) { s = s * 10 + x; } tester.export(s);"#, JsValue::Number(123.0));
}

#[test]
fn test_object_spread_in_literal() {
    assert_js(r#"var o = {a: 1, ...{b: 2, c: 3}, c: 4}; tester.export(o.a + o.b * 10 + o.c * 100);"#, JsValue::Number(421.0));
}

#[test]
fn test_object_rest_in_destructuring() {
    assert_js(r#"var {a: x, ...r} = {a: 1, b: 2, c: 3}; tester.export(x + r.b * 10 + r.c * 100 + ("a" in r ? 1000 : 0));"#, JsValue::Number(321.0));
}

#[test]
fn test_reserved_word_as_object_literal_key() {
    assert_js(r#"var o = {insert: 45, delete: 46}; tester.export(o["delete"]);"#, JsValue::Number(46.0));
}

#[test]
fn test_reserved_word_in_dot_property_access() {
    assert_js(r#"var o = {}; o["delete"] = 46; tester.export(o.delete);"#, JsValue::Number(46.0));
}

#[test]
fn test_prefix_increment_on_property() {
    assert_js(r#"var t = {current: 1}; var r = {}; r.current = ++t.current; tester.export(r.current * 10 + t.current);"#, JsValue::Number(22.0));
}

#[test]
fn test_spread_in_array_literal() {
    assert_js(r#"var a = [2, 3]; var b = [1, ...a, 4]; tester.export(b[0] + b[1] * 10 + b[2] * 100 + b[3] * 1000);"#, JsValue::Number(4321.0));
}

#[test]
fn test_top_level_var_and_window_property_are_the_same() {
    assert_js(r#"var x = 3; window.x = x + 1; tester.export(x);"#, JsValue::Number(4.0));
}

#[test]
fn test_undefined_as_parameter_name_shadows_global() {
    assert_js(r#"(function (a, undefined) { tester.export(a + undefined); })(4, 3);"#, JsValue::Number(7.0));
}

#[test]
fn test_undefined_as_object_key() {
    assert_js(r#"var o = {"undefined": 1}; o[undefined] = o[undefined] + 6; tester.export(o["undefined"]);"#, JsValue::Number(7.0));
}

#[test]
fn test_boolean_as_object_key() {
    assert_js(r#"var o = {}; o[true] = 1; o["false"] = 2; tester.export(o["true"] * 10 + o[false]);"#, JsValue::Number(12.0));
}

#[test]
fn test_assignment_expression_evaluates_to_assigned_value() {
    assert_js(r#"var a; tester.export(a = 7);"#, JsValue::Number(7.0));
}

#[test]
fn test_trailing_comma_in_call_arguments_and_array_literal() {
    assert_js(
        r#"function combine(a, b) { return a + b * 10; } const list = [combine(1, 2,),3,]; var s = 0; for (let x of list) { s = s * 100 + x; } tester.export(s);"#,
    JsValue::Number(2103.0));
}

#[test]
fn test_getter_in_object_literal() {
    assert_js(r#"var o = {get x() { return 42; }}; tester.export(o.x);"#, JsValue::Number(42.0));
}

#[test]
fn test_array_index_out_of_bounds_is_undefined() {
    assert_js(r#"var a = [5]; tester.export(a[1] === undefined ? 7 : 0);"#, JsValue::Number(7.0));
}

#[test]
fn test_arrow_function_with_rest_parameter() {
    assert_js(r#"var f = (...t) => t[0] + t[1] * t[2]; tester.export(f(1, 2, 3));"#, JsValue::Number(7.0));
}

#[test]
fn test_default_value_in_object_destructuring() {
    assert_js(r#"var {a: x = 5, b: y = 7} = {a: 1}; tester.export(x * 10 + y);"#, JsValue::Number(17.0));
}

#[test]
fn test_number_smaller_than_undefined_is_false() {
    assert_js(r#"var o = {}; tester.export(5 < o.missing);"#, JsValue::Boolean(false));
}

#[test]
fn test_number_as_object_key() {
    assert_js(r#"var o = {}; o[57] = 1; o[57] = o[57] + 6; tester.export(o["57"]);"#, JsValue::Number(7.0));
}

#[test]
fn test_const_declaration_in_for_of_loop() {
    assert_js(r#"var s = 0; for (const x of [1, 2, 3]) { s = s * 10 + x; } tester.export(s);"#, JsValue::Number(123.0));
}

#[test]
fn test_shorthand_properties_in_object_literal_and_destructuring() {
    assert_js(r#"var a = 3; var b = 4; var f = ({ a, b }) => a * 10 + b; tester.export(f({ b, a }));"#, JsValue::Number(34.0));
}

#[test]
fn test_number_times_undefined_is_nan() {
    // NaN is the only value not equal to itself, this avoids needing isNaN().
    assert_js(r#"var o = {}; var x = 1 * o.missing; tester.export(x !== x);"#, JsValue::Boolean(true));
}

#[test]
fn test_spreading_undefined_in_array_literal_does_not_crash() {
    assert_js(r#"try { var a = [...undefined]; } finally { tester.export(7); }"#, JsValue::Number(7.0));
}

#[test]
fn test_loose_equality_of_undefined_and_number() {
    assert_js(r#"var o = {}; tester.export(o.missing == 1);"#, JsValue::Boolean(false));
}

#[test]
fn test_primitive_is_not_instanceof_function() {
    assert_js(r#"function F() {} var e = 5; tester.export(!(e instanceof F));"#, JsValue::Boolean(true));
}

#[test]
fn test_logical_or_assignment_only_assigns_when_falsy() {
    assert_js(r#"var wp; (wp ||= {}).hooks = 3;
                 var n = 1; var o = { get a() { return n; } }; o.a ||= 5; n = 2;
                 tester.export(wp.hooks * 10 + o.a);"#, JsValue::Number(32.0));
}

#[test]
fn test_array_destructuring_with_skipped_element() {
    assert_js(r#"var s; [,s] = [1, 2]; tester.export(s);"#, JsValue::Number(2.0));
}

#[test]
fn test_standalone_block_statement() {
    assert_js(r#"var a = 3; { let b = a + 4; a = b * 2; } tester.export(a);"#, JsValue::Number(14.0));
}
