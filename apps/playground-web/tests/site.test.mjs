/**
 * Éprouve le module construit par build.sh.
 * Exécution : `node --test apps/playground-web/tests/site.test.mjs`
 */
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";

const site = new URL("../../../target/site/", import.meta.url);
const module = await import(new URL("urban_json_playground_web.js", site));
module.initSync({ module: readFileSync(new URL("urban_json_playground_web_bg.wasm", site)) });

const call = (name, request) => JSON.parse(module.handle(name, request ? JSON.stringify(request) : ""));
const transform = (template, source = null) =>
  call("transform", { template, source: JSON.stringify(source) });

test("tous les fichiers de la page sont là", () => {
  for (const file of ["index.html", "engine.js", "worker.js", "jslt-editor/jslt-editor.js", "jslt-editor/jslt-editor.css"])
    assert.ok(existsSync(new URL(file, site)), file);
});

test("les exemples s'exécutent", () => {
  for (const example of call("examples").data.examples) {
    const reply = call("transform", example);
    assert.ok(reply.ok, `${example.name} : ${JSON.stringify(reply.data)}`);
  }
});

test("une erreur est rendue, pas levée", () => {
  const { ok, data } = transform("{ ~ }");
  assert.equal(ok, false);
  assert.match(data.error, /ligne 1/);
});

test("l'heure et le hasard viennent du navigateur", () => {
  const { r, u } = transform('{ "r": now(true), "u": uuid() }').data.result;
  assert.ok(Math.abs(Date.parse(r.replace(/(Z|\+00:00)?$/, "Z")) - Date.now()) < 60_000, r);
  assert.match(u, /^[0-9a-f]{8}-[0-9a-f]{4}-4/);
});

test("une imbrication excessive est une erreur du moteur", () => {
  for (const depth of [100, 128, 5000]) {
    const template = "[".repeat(depth) + "1" + "]".repeat(depth);
    const { ok, data } = transform(template);
    assert.ok(ok || typeof data.error === "string", String(depth));
  }
  assert.ok(transform('{ "a": 1 }').ok, "le moteur répond encore");
});
