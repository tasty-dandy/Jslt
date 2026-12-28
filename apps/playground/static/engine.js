/** Appelle le moteur à travers le serveur ; rend `{ ok, data }`. */
export async function call(name, request) {
  const options = request && { method: "POST", body: JSON.stringify(request) };
  const response = await fetch(`api/${name}`, options);
  return { ok: response.ok, data: await response.json() };
}
