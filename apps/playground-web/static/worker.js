import init, { handle } from "./urban_json_playground_web.js";

const ready = init();

self.onmessage = async ({ data: { id, name, body } }) => {
  try {
    await ready;
    self.postMessage({ id, reply: JSON.parse(handle(name, body)) });
  } catch (error) {
    self.postMessage({ id, crash: String(error) });
  }
};
