//! Playground sans serveur : le moteur, compilé en WebAssembly, s'exécute dans
//! le navigateur. Rien de ce qui est saisi ne quitte la page.

use wasm_bindgen::prelude::wasm_bindgen;

/// Traite un appel comme le ferait le serveur. Le texte rendu est l'objet JSON
/// `{"ok": …, "data": …}`.
#[wasm_bindgen]
pub fn handle(name: &str, body: &str) -> String {
    let reply = urban_json_playground_core::handle(name, body);
    format!(r#"{{"ok":{},"data":{}}}"#, reply.status == 200, reply.body)
}
