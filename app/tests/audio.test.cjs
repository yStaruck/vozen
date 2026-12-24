const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const { readFileSync } = require("node:fs");

// Run the real UI handlers with a fake DOM, IPC and clock.
const source = readFileSync(require.resolve("../ui/app.js"), "utf8");
const flush = () => new Promise((resolve) => setImmediate(resolve));
const noop = () => {};

async function studio(saved = {}, inputs = ["Mic"], outputs = ["Cabo", "Fone"]) {
  const calls = [], timers = [], elements = {}, clock = { now: 0 };
  const element = () => ({
    style: { setProperty: noop }, classList: { toggle: noop }, dataset: {},
    append: noop, setAttribute: noop, checked: false, options: [],
    addEventListener(key, fn) { this[key] = fn; },
    replaceChildren(...options) { this.options = options; },
    get selectedOptions() { return this.options.filter((o) => o.value === this.value); },
    getContext: () => ({ setTransform: noop, clearRect: noop, fillRect: noop }),
  });
  const get = (id) => elements[id] ??= element();
  const levels = { alive: true, input: -30, output: -30, gaps: 0 };
  const starts = [];
  async function invoke(cmd, args) {
    calls.push(cmd);
    if (cmd === "start") starts.push(args);
    if (cmd === "list_devices") return { inputs, outputs, cable: 0 };
    if (cmd === "levels") return levels;
  }
  const ui = vm.createContext({
    window: { __TAURI__: { core: { invoke } }, addEventListener: noop },
    document: { body: element(), getElementById: get, querySelectorAll: () => [], createElement: element },
    Option: class { constructor(text, value) { this.textContent = text; this.value = String(value); } },
    localStorage: { getItem: () => JSON.stringify(saved), setItem: (_, s) => Object.assign(saved, JSON.parse(s)) },
    familia: { iniciar: noop, prefs: () => ({ ligarAoAbrir: true }) },
    getComputedStyle: () => ({ getPropertyValue: noop }),
    performance: { now: () => clock.now }, setTimeout: (fn) => timers.push(fn),
  });
  vm.runInContext(source, ui);
  await flush();
  const tick = () => Promise.all(timers.splice(0).map((fn) => fn()));
  return { get, calls, timers, levels, starts, clock, tick };
}

test("com Antes ligado, a tela não diz que a voz vai tratada", async () => {
  const { get, tick } = await studio({ input: "Mic", output: "Cabo" });
  get("before").click();
  await tick();
  assert.equal(get("state").textContent, "Som original");
  assert.equal(get("detail").textContent, "Os outros ouvem sua voz sem tratamento");
  get("after").click();
  await tick();
  assert.equal(get("detail").textContent, "Os outros ouvem a voz tratada");
});

test("calar pelo atalho aparece na tela, e o atraso mostrado é o medido", async () => {
  const { get, tick, levels, calls } = await studio({ input: "Mic", output: "Cabo" });
  assert.ok(calls.includes("mute_shortcut"));
  Object.assign(levels, { delay_ms: 63, effect_ms: 0, muted: false });
  await tick();
  assert.equal(get("latency").textContent, "Atraso: 65 ms");
  assert.equal(get("mute").disabled, false);
  levels.muted = true;
  await tick();
  assert.equal(get("state").textContent, "Microfone calado");
  assert.equal(get("mute").textContent, "Voltar a falar");
  get("mute").click();
  assert.ok(calls.includes("mute"));
});

test("tropeço ao abrir não vira aviso; falha depois disso vira", async () => {
  const { get, tick, levels, clock } = await studio({ input: "Mic", output: "Cabo" });
  clock.now = 500;
  levels.gaps = 1;
  await tick();
  assert.equal(get("detail").textContent, "Os outros ouvem a voz tratada");
  clock.now = 3000;
  levels.gaps = 2;
  await tick();
  assert.match(get("detail").textContent, /O som falhou/);
});

test("nomes repetidos exigem escolha, inclusive no cabo", async () => {
  const { get, calls } = await studio({ input: "Mic", output: "Cabo" }, ["Mic", "Mic"], ["Cabo", "Cabo"]);
  assert.equal(get("input").value, "");
  assert.equal(get("output").value, "");
  assert.ok(!calls.includes("start"));
});

test("envia a escolha original e não troca um nome ambíguo pelo cabo ao voltar", async () => {
  const saved = {};
  const outputs = ["Cabo", "USB", "USB"];
  const { get, starts } = await studio(saved, ["Mic"], outputs);
  get("input").value = "0";
  get("output").value = "2";
  outputs[2] = "Outro";
  await get("power").click();
  assert.equal(starts[0].output.name, "USB");
  assert.equal(starts[0].output.index, 2);
  const next = await studio(saved, ["Mic"], outputs);
  assert.equal(next.get("output").value, "");
  assert.equal(next.starts.length, 0);
});

test("guarda a saída sugerida depois de ligar e volta a ligar sozinho", async () => {
  const saved = {};
  const { get } = await studio(saved);
  get("input").value = "0";
  await get("power").click();
  assert.equal(saved.input, "Mic");
  assert.equal(saved.output, "Cabo");
  assert.ok((await studio(saved)).calls.includes("start"));
});

test("troca de fone cancela calibração e leva só um ciclo de leitura adiante", async () => {
  const { get, timers, calls, levels } = await studio({ input: "Mic", output: "Cabo" });
  await get("calibrate").click();
  assert.equal(get("calibrate").disabled, true);
  get("phones").value = "1";
  get("phones").change();
  await flush();
  assert.equal(get("calibrate").disabled, false);
  assert.equal(timers.length, 2);
  calls.length = 0;
  get("monitor").checked = true;
  levels.monitor_failed = true;
  await Promise.all(timers.splice(0).map((fn) => fn()));
  assert.equal(timers.length, 1);
  assert.deepEqual(calls, ["levels", "apply"]);
  assert.equal(get("monitor").checked, false);
  assert.equal(get("state").textContent, "Ligado");
});
