//! Agrégation par clé calculée. Le résultat est un objet `{ clé: … }`, donc
//! réductible par `entries`.

use std::sync::Arc;

use indexmap::IndexMap;

use super::aggregate::{mean, total};
use super::prelude::*;

type Groups = IndexMap<Arc<str>, Vec<Value>>;

fn grouped(groups: Groups, reduce: impl Fn(Vec<Value>) -> Result<Value>) -> Result<Value> {
    let members: Result<Object> = groups.into_iter().map(|(label, values)| Ok((label, reduce(values)?))).collect();
    members.map(Value::from)
}

fn groupby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let key = args.lazy(1);
    on_array(args.get(0), |items| {
        if to_bool(args.get(2)) {
            let mut root = Object::new();
            for item in items.iter() {
                let parts = match ctx.evaluate_for(item, key)? {
                    Value::Array(parts) if !parts.is_empty() => parts,
                    other => {
                        return Err(Error::new(format!(
                            "groupby imbriqué attend un tableau de clefs non vide, reçu : {}",
                            other.repr()
                        )));
                    }
                };
                nest(&mut root, &parts, item)?;
            }
            return Ok(Value::from(root));
        }
        let mut groups = Groups::new();
        for item in items.iter() {
            groups.entry(ctx.evaluate_for(item, key)?.to_text()).or_default().push(item.clone());
        }
        grouped(groups, |values| Ok(Value::from(values)))
    })
}

/// Range un élément sous un niveau d'objet par composante de la clé.
fn nest(node: &mut Object, parts: &[Value], item: &Value) -> Result<()> {
    // Des clés de longueurs différentes mettraient éléments et sous-groupe sous le même nom.
    let inconsistent = || Error::new("groupby imbriqué : profondeur de clef incohérente entre les éléments");
    let Some((part, rest)) = parts.split_first() else { return Ok(()) };
    let label = part.to_text();
    if rest.is_empty() {
        match node.entry(label).or_insert_with(|| Value::from(Vec::<Value>::new())) {
            Value::Array(items) => Arc::make_mut(items).push(item.clone()),
            _ => return Err(inconsistent()),
        }
        return Ok(());
    }
    match node.entry(label).or_insert_with(|| Value::from(Object::new())) {
        Value::Object(child) => nest(Arc::make_mut(child), rest, item),
        _ => Err(inconsistent()),
    }
}

fn countby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut counts: IndexMap<Arc<str>, usize> = IndexMap::new();
        for item in items.iter() {
            *counts.entry(ctx.evaluate_for(item, args.lazy(1))?.to_text()).or_default() += 1;
        }
        Ok(Value::object(counts))
    })
}

fn aggregate(
    ctx: &mut Context<'_>,
    args: &Args<'_>,
    name: &str,
    reduce: fn(&[Value]) -> Result<Value>,
) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut groups = Groups::new();
        for item in items.iter() {
            let label = ctx.evaluate_for(item, args.lazy(1))?.to_text();
            let number = ctx.evaluate_for(item, args.lazy(2))?;
            if !number.is_number() {
                return Err(Error::new(format!("{name} attend un nombre par élément, reçu : {}", number.repr())));
            }
            groups.entry(label).or_default().push(number);
        }
        grouped(groups, |values| reduce(&values))
    })
}

fn sumby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    aggregate(ctx, args, "sumby", total)
}

fn avgby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    aggregate(ctx, args, "avgby", mean)
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("avgby(source, key, value)", avgby).describe("Moyenne par clef calculée, en un objet { clef: moyenne } (la valeur par défaut est l'élément)", "Mean per computed key, as an object { key: mean } (the value defaults to the element)").lazy_args(&[1, 2]),
        FunctionInfo::new("countby(source, key)", countby).describe("Compte les éléments d'un tableau par clef calculée, en un objet { clef: nombre }", "Counts the elements of an array per computed key, as an object { key: count }").lazy_args(&[1]),
        FunctionInfo::new("groupby(source, key, nested)", groupby).describe("Regroupe un tableau en un objet { clef: éléments }, clef calculée par élément ; nested imbrique un niveau par clef d'un tableau de clefs", "Groups an array into an object { key: elements }, key computed per element; nested adds one level per key of an array of keys").lazy_args(&[1]),
        FunctionInfo::new("sumby(source, key, value)", sumby).describe("Somme par clef calculée, en un objet { clef: somme } (la valeur par défaut est l'élément)", "Sum per computed key, as an object { key: sum } (the value defaults to the element)").lazy_args(&[1, 2]),
    ]
}
