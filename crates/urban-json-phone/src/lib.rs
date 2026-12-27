//! Plugin urban-json : validation de numéros de téléphone (`phoneisvalid`),
//! avec les règles de libphonenumber.

use rlibphonenumber::PHONE_NUMBER_UTIL;
use rlibphonenumber::enums::Region;
use urban_json::support::strip;
use urban_json::{Args, Context, FunctionInfo, FunctionRegistry, Result, Value};

/// Vrai si le numéro est valide. `+` ou `00` en tête le rend international ;
/// sinon il se lit dans la région donnée, sans laquelle rien ne permet de le lire.
fn is_valid(number: &str, region: &str) -> bool {
    let international = match number.strip_prefix("00") {
        Some(rest) => Some(format!("+{rest}")),
        None => number.starts_with('+').then(|| number.to_string()),
    };
    let parsed = match international {
        Some(number) => PHONE_NUMBER_UTIL.parse(&number, None),
        None => {
            let Ok(region) = strip(region).to_uppercase().parse::<Region>() else {
                return false;
            };
            PHONE_NUMBER_UTIL.parse(number, Some(region))
        }
    };
    parsed.is_ok_and(|number| number.is_valid())
}

fn phoneisvalid(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(is_valid(strip(&args.get(0).to_text()), &args.get(1).to_text())))
}

/// Ajoute `phoneisvalid` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(
        FunctionInfo::new("phoneisvalid(phone_number, default_region)", phoneisvalid).returns("bool").describe(
            "Vrai si le numéro de téléphone est valide (international avec + ou 00, sinon selon la région ISO donnée)",
            "True when the phone number is valid (international with + or 00, otherwise for the given ISO region)",
        ),
    );
}
