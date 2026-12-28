//! Fonctions du cœur, un module par famille.

mod access;
mod aggregate;
mod basics;
mod by_key;
mod calendar;
mod collection;
mod culture;
mod date_mask;
mod dates;
mod decimal;
mod deep;
mod encoding;
mod folding;
mod formatting;
mod grouping;
mod iteration;
mod maths;
mod misc;
mod numbers;
mod objects;
mod ordering;
mod outputs;
mod pattern;
mod quality;
mod regexes;
mod rounding;
mod schema;
mod schema_check;
mod sequences;
mod similarity;
pub mod support;
mod text;
mod text_parts;
mod types;
mod writers;

use crate::registry::{FunctionInfo, FunctionRegistry};

/// Ce dont presque tous les modules de fonctions ont besoin.
mod prelude {
    pub(super) use super::support::*;
    pub(super) use crate::error::{Error, Result};
    pub(super) use crate::registry::FunctionInfo;
    pub(super) use crate::runtime::{Args, Context};
    pub(super) use crate::value::{Object, Value};
}

/// Enregistre toutes les fonctions du cœur ; chacune a sa page de référence.
pub(crate) fn register(registry: &mut FunctionRegistry) {
    let families: [fn() -> Vec<FunctionInfo>; 27] = [
        access::functions,
        aggregate::functions,
        basics::functions,
        by_key::functions,
        collection::functions,
        dates::functions,
        deep::functions,
        encoding::functions,
        folding::functions,
        formatting::functions,
        grouping::functions,
        iteration::functions,
        maths::functions,
        misc::functions,
        numbers::functions,
        objects::functions,
        ordering::functions,
        outputs::functions,
        quality::functions,
        regexes::functions,
        rounding::functions,
        schema::functions,
        sequences::functions,
        similarity::functions,
        text::functions,
        text_parts::functions,
        types::functions,
    ];
    for function in families.into_iter().flat_map(|family| family()) {
        let page = format!("fonctions/{}", function.name.to_lowercase());
        registry.register(function.doc(&page));
    }
}
