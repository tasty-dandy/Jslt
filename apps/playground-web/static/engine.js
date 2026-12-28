/**
 * Le moteur tourne dans un fil à part : un template trop long ne fige pas la
 * page, et s'interrompt.
 */
const TIME_LIMIT = 10_000;

let worker = null;
let nextId = 0;
const pending = new Map();

/** Arrête le fil ; le prochain appel en démarrera un neuf. */
function restart(message) {
  worker?.terminate();
  worker = null;
  for (const answer of pending.values()) answer({ ok: false, data: { error: message } });
  pending.clear();
}

function start() {
  worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });
  worker.onmessage = ({ data: { id, reply, crash } }) => {
    // Après un arrêt brutal, la mémoire du module n'est plus sûre.
    if (crash) return restart(`le moteur s'est arrêté : ${crash}`);
    pending.get(id)?.(reply);
    pending.delete(id);
  };
  worker.onerror = () => restart("le moteur n'a pas pu être chargé");
}

/** Appelle le moteur ; rend `{ ok, data }`. */
export function call(name, request) {
  if (!worker) start();
  const id = nextId++;
  return new Promise((resolve) => {
    const seconds = TIME_LIMIT / 1000;
    const timer = setTimeout(() => restart(`calcul interrompu après ${seconds} secondes`), TIME_LIMIT);
    pending.set(id, (reply) => {
      clearTimeout(timer);
      resolve(reply);
    });
    worker.postMessage({ id, name, body: request ? JSON.stringify(request) : "" });
  });
}
