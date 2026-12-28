//! Débit du moteur sur de grands tableaux.
//!
//! ```bash
//! cargo bench -p urban-json                       # 20 000 éléments, 7 mesures
//! cargo bench -p urban-json -- 50000 9
//! ```
//!
//! Les chiffres dépendent de la machine : ils servent à comparer deux versions.

use std::time::{Duration, Instant};

use urban_json::{Error, Template, Value};

const SIMPLE: &str = r#"[ { "$source": $.items, "id": $.id, "name": $.name } ]"#;

const TYPED: &str = r#"[ { "$source": $.items,
    "id": $.id #integer,
    "name": $.name,
    "total": $.a + $.b,
    "flag": when($.a > $.b) { "true": "hi", "default": "lo" } } ]"#;

const NESTED: &str = r#"[ { "$source": $.groups,
    "g": $.key,
    "rows": [ { "$source": $.items, "v": $.v, "double": $.v + $.v } ] } ]"#;

fn items(size: i64) -> Value {
    let item = |i: i64| {
        Value::object([
            ("id", Value::from(i.to_string())),
            ("name", Value::from(format!("n{i}"))),
            ("a", Value::from(i)),
            ("b", Value::from(size - i)),
        ])
    };
    Value::object([("items", Value::array((0..size).map(item)))])
}

fn groups(count: i64) -> Value {
    let group = |g: i64| {
        let items = Value::array((0..100).map(|i| Value::object([("v", g * 100 + i)])));
        Value::object([("key", Value::from(format!("g{g}"))), ("items", items)])
    };
    Value::object([("groups", Value::array((0..count).map(group)))])
}

fn median(repeats: usize, mut run: impl FnMut() -> Result<Value, Error>) -> Result<Duration, Error> {
    run()?;
    let mut times = Vec::new();
    for _ in 0..repeats.max(1) {
        let start = Instant::now();
        std::hint::black_box(run()?);
        times.push(start.elapsed());
    }
    times.sort();
    Ok(times[times.len() / 2])
}

fn main() -> Result<(), Error> {
    let mut numbers = std::env::args().skip(1).filter_map(|argument| argument.parse::<u32>().ok());
    let size = i64::from(numbers.next().unwrap_or(20_000));
    let repeats = numbers.next().unwrap_or(7) as usize;
    println!("{size} éléments, médiane de {repeats} mesures\n");
    let count = (size / 100).max(1);
    for (label, template, source, produced) in [
        ("simple", SIMPLE, items(size), size),
        ("typé + when + cast", TYPED, items(size), size),
        ("imbriqué", NESTED, groups(count), count * 100),
    ] {
        let template = Template::parse(template)?;
        let time = median(repeats, || template.transform(&source))?;
        let rate = produced as f64 / time.as_secs_f64();
        println!("{label:<20} {:>9.2} ms {rate:>14.0} éléments/s", time.as_secs_f64() * 1000.0);
    }
    Ok(())
}
