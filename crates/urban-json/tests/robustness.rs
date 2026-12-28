//! Entrées démesurées ou hostiles : une erreur lisible, jamais un plantage.

use urban_json::{MAX_DEPTH, Options, Template, Value};

fn nested(depth: usize) -> Value {
    (0..depth).fold(
        Value::Null,
        |inner, index| {
            if index % 2 == 0 { Value::array([inner]) } else { Value::object([("a", inner)]) }
        },
    )
}

fn transform(template: &str, source: &Value) -> Result<Value, urban_json::Error> {
    Template::parse(template)?.transform(source)
}

#[test]
fn deep_templates_are_refused() {
    for (open, close) in [("(", ")"), ("[", "]"), ("{ \"a\": ", "}"), ("upper(", ")"), ("!(", ")")] {
        for depth in [100, 100_000] {
            let template = format!("{}1{}", open.repeat(depth), close.repeat(depth));
            if let Ok(template) = Template::parse(&template) {
                let _ = template.transform(&Value::Null);
                let _ = template.to_source();
                let _ = template.debug(&Value::Null, Options::default(), &Default::default());
            } else if depth == 100 && open != "(" && open != "!(" {
                panic!("{open} imbriqué {depth} fois devrait passer");
            }
        }
    }
    let chain = vec!["1"; 100_000].join(" + ");
    let _ = Template::parse(&chain).map(|template| template.transform(&Value::Null));
}

#[test]
fn deep_values_go_through_every_recursive_function() {
    let source = Value::object([("v", nested(MAX_DEPTH - 1))]);
    for call in [
        "walk($.v, $)",
        "prune($.v, \"empty\")",
        "flattenobject($.v)",
        "unflatten(flattenobject($.v), null, true)",
        "flatten($.v)",
        "schema($.v)",
        "schemaisvalid($.v, schema($.v))",
        "sort([$.v, $.v])",
        "contains([$.v], $.v)",
        "intersect([$.v], [$.v])",
        "mode([$.v, $.v])",
        "merge($.v[0], $.v[0], true, true)",
        "$..a",
        "$.v + \"\"",
        "sum($.v)",
        "parsejson(concat($.v))",
    ] {
        let _ = transform(&format!("{{ \"r\": {call} }}"), &source);
    }
    for mode in ["to_json(true, true)", "to_yaml()", "to_xml()", "to_csv()", "to_block()"] {
        let template = format!("{{ \"$directives\": {{ \"output\": {{ \"mode\": {mode} }} }}, \"r\": $.v }}");
        let _ = Template::parse(&template).unwrap().render(&source);
    }
}

#[test]
fn values_cannot_be_deepened_without_end() {
    let source = Value::object([("l", Value::array(0..5000i64))]);
    assert!(transform("{ \"r\": reduce($.l, [$.acc], 1) }", &source).is_err());
    let long_path = vec!["a"; 5000].join(".");
    let source = Value::object([("p", Value::from(long_path.as_str())), ("o", Value::object([(&*long_path, 1i64)]))]);
    assert!(transform("{ \"r\": setpath({}, $.p, 1) }", &source).is_err());
    assert!(transform("{ \"r\": unflatten($.o) }", &source).is_err());
}

#[test]
fn enormous_requests_are_refused() {
    for call in [
        "repeat(\"abc\", 1e15)",
        "padleft(\"a\", 1e15)",
        "range(0, 1e15)",
        "shiftleft(1, 1e12)",
        "tobase(1, 2, 1e12)",
        "regexismatch(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa!\", \"^(a|a)*(?=b)b$\") == 1",
    ] {
        let result = transform(&format!("{{ \"r\": {call} }}"), &Value::Null);
        assert!(call.starts_with("regex") || result.is_err(), "{call} : {result:?}");
    }
}
