const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const { readFileSync } = require("node:fs");

// Run the real UI handlers with a fake DOM, IPC and clock.
const source = readFileSync(require.resolve("../ui/app.js"), "utf8");
const flush = () => new Promise((resolve) => setImmediate(resolve));
const noop = () => {};

async function studio(saved = {}, inputs = ["Mic"], outputs = ["Cabo", "Fone"], devices = {}, answers = {}) {
  const calls = [], timers = [], elements = {}, clock = { now: 0 };
  const element = () => ({
    style: { setProperty: noop }, classList: { toggle: noop }, dataset: {},
    append: noop, setAttribute: noop, checked: false, options: [],
    addEventListener(key, fn) { this[key] = fn; },
    replaceChildren(...options) { this.options = options; },
    get selectedOptions() { return this.options.filter((o) => o.value === this.value); },
    getContext: () => ({ setTransform: noop, clearRect: noop, fillRect: noop, beginPath: noop, roundRect: noop, fill: noop }),
  });
  const get = (id) => elements[id] ??= element();
  const levels = { alive: true, input: -30, output: -30, gaps: 0 };
  const starts = [];
  async function invoke(cmd, args) {
    calls.push(cmd);
    if (cmd === "start") starts.push(args);
    if (cmd === "list_devices") return { inputs, outputs, cable: 0, ...devices };
    if (answers[cmd]) return answers[cmd](args);
    if (cmd === "levels") return levels;
  }
  const ui = vm.createContext({
    window: { __TAURI__: { core: { invoke } }, addEventListener: noop },
    document: { body: element(), getElementById: get, querySelectorAll: () => [], createElement: element },
    Option: class { constructor(text, value) { this.textContent = text; this.value = String(value); } },
    localStorage: { getItem: () => JSON.stringify(saved), setItem: (_, s) => Object.assign(saved, JSON.parse(s)) },
    familia: { iniciar: noop, prefs: () => ({ ligarAoAbrir: true }) },
    getComputedStyle: () => ({ getPropertyValue: noop }),
    performance: { now: () => clock.now }, setTimeout: (fn) => timers.push(fn), setInterval: () => 1, clearInterval: noop,
  });
  vm.runInContext(source, ui);
  await flush();
  const tick = () => Promise.all(timers.splice(0).map((fn) => fn()));
  return { ui, get, calls, timers, levels, starts, clock, tick };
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
  assert.ok(calls.includes("app_shortcut"));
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

test("cabo desativado mostra Ativar o cabo, e não que falta instalar", async () => {
  const devices = { cable: null, cable_off: true };
  const { get, calls } = await studio({}, ["Mic"], ["Fone"], devices, {
    enable_cable: () => Object.assign(devices, { cable: 0, cable_off: false }),
  });
  assert.equal(get("cable-off").hidden, false);
  assert.equal(get("cable").hidden, true);
  await get("enable-cable").click();
  await flush();
  assert.ok(calls.includes("enable_cable"));
  assert.equal(get("cable-off").hidden, true);
});

test("se o Windows recusar a ativação, a tela mostra o caminho manual", async () => {
  const { get, calls } = await studio({}, ["Mic"], ["Fone"], { cable: null, cable_off: true }, {
    enable_cable: () => { throw "Não deu"; },
  });
  await get("enable-cable").click();
  await flush();
  assert.equal(get("cable-manual").hidden, false);
  get("sound-panel").click();
  assert.ok(calls.includes("sound_settings"));
});

test("sem cabo nenhum, a tela pede a instalação", async () => {
  const { get } = await studio({}, ["Mic"], ["Fone"], { cable: null, cable_off: false });
  assert.equal(get("cable").hidden, false);
  assert.equal(get("cable-off").hidden, true);
});

test("o fone começa na saída padrão do Windows, nunca no cabo", async () => {
  const outputs = ["Cabo", "Fone"];
  assert.equal((await studio({}, ["Mic"], outputs, { default_output: 1 })).get("phones").value, "1");
  assert.notEqual((await studio({}, ["Mic"], outputs, { default_output: 0 })).get("phones").value, "0");
  const chosen = await studio({ phones: "" }, ["Mic"], outputs, { default_output: 1 });
  assert.notEqual(chosen.get("phones").value, "1", "quem escolheu Nenhum fica sem fone");
});

const CABLE = ["CABLE Input", "Fones de ouvido (USB MIC)", "Alto-falantes"];
const MICS = ["CABLE Output (VB-Audio Virtual Cable)", "Microfone (USB MIC)"];

test("a ponta do cabo não aparece como microfone, e o do Windows já vem escolhido", async () => {
  const saved = { input: MICS[0], output: CABLE[0] };
  const { get, starts } = await studio(saved, MICS, CABLE, { default_input: MICS[1] });
  assert.ok(get("input").options.every((o) => !o.textContent.startsWith("CABLE")));
  assert.equal(get("input").value, "1");
  await get("power").click();
  assert.deepEqual({ ...starts.at(-1).input }, { index: 1, name: MICS[1] });
});

test("escolher o fone já liga a própria voz nele, e isso fica guardado", async () => {
  const saved = { input: MICS[1], output: CABLE[0], phones: "" };
  const { get, starts } = await studio(saved, MICS, CABLE);
  assert.equal(get("monitor").checked, false);
  get("phones").value = "1";
  get("phones").change();
  await flush();
  assert.equal(get("monitor").checked, true);
  assert.equal(starts.at(-1).monitor.index, 1);
  assert.match(get("phones-hint").textContent, /está saindo aqui/);
  assert.equal((await studio(saved, MICS, CABLE)).get("monitor").checked, true);
});

test("caixa de som não liga a própria voz sozinha, para não apitar", async () => {
  const saved = { input: MICS[1], output: CABLE[0], phones: "" };
  const { get } = await studio(saved, MICS, CABLE);
  get("phones").value = "2";
  get("phones").change();
  await flush();
  assert.equal(get("monitor").checked, false);
  assert.equal(get("hear").hidden, false);
  get("hear").click();
  assert.equal(get("monitor").checked, true);
  assert.equal((await studio(saved, MICS, CABLE)).get("monitor").checked, false);
});

test("microfone em silêncio total vira aviso", async () => {
  const { get, tick, levels, clock } = await studio({ input: MICS[1], output: CABLE[0] }, MICS, CABLE);
  levels.input = -180;
  clock.now = 3000;
  await tick();
  assert.equal(get("state").textContent, "Ligado");
  clock.now = 5000;
  await tick();
  assert.equal(get("state").textContent, "Microfone sem som");
  levels.input = -60;
  await tick();
  assert.equal(get("state").textContent, "Ligado");
});

test("se ouvir no fone não é alerta; na caixa de som é", async () => {
  const saved = { input: MICS[1], output: CABLE[0], phones: CABLE[1], hear: true };
  const { get, tick } = await studio(saved, MICS, CABLE);
  await tick();
  assert.equal(get("detail").textContent, "Você está se ouvindo no fone");
  get("phones").value = "2";
  get("phones").change();
  await flush();
  get("hear").click();
  await flush();
  await tick();
  assert.match(get("detail").textContent, /apito/);
});

test("gravar a sessão: começa, mostra o tempo, salva ao desligar e diz onde ficou", async () => {
  const stamps = [];
  const answers = { session_start: ({ stamp }) => { stamps.push(stamp); }, session_end: () => "Vozen x.wav" };
  const { get, tick, calls } = await studio({ input: "Mic", output: "Cabo" }, undefined, undefined, undefined, answers);
  assert.equal(get("take").disabled, false);
  await get("take").click();
  assert.match(stamps[0], /^\d{4}-\d\d-\d\d \d\d-\d\d-\d\d$/);
  assert.match(get("take-label").textContent, /^Parar 0:0/);
  await tick();
  assert.match(get("detail").textContent, /^Gravando/);
  await get("power").click();
  await flush();
  assert.ok(calls.indexOf("session_end") < calls.lastIndexOf("stop"), "fecha o arquivo antes de desligar o motor");
  assert.equal(get("take-label").textContent, "Gravar");
  assert.match(get("detail").textContent, /Vozen x\.wav/);
  assert.equal(get("take").disabled, true);
});

test("gravação que falha explica e deixa tentar de novo", async () => {
  const answers = { session_start: () => { throw "Não consegui criar a pasta"; } };
  const { get, tick } = await studio({ input: "Mic", output: "Cabo" }, undefined, undefined, undefined, answers);
  await get("take").click();
  assert.equal(get("take-label").textContent ?? "Gravar", "Gravar");
  await tick();
  assert.equal(get("detail").textContent, "Não consegui criar a pasta");
  assert.equal(get("take").disabled, false);
});

test("os arquivos da tela não disputam o mesmo nome de função", () => {
  const seen = new Map();
  for (const file of ["familia.js", "app.js", "gravacoes.js", "pads.js"]) {
    const text = readFileSync(require.resolve(`../ui/${file}`), "utf8");
    for (const [, name] of text.matchAll(/^(?:async )?function (\w+)|^(?:const|let) \w+/gm)) {
      if (!name) continue;
      assert.equal(seen.get(name), undefined, `${name} está em ${seen.get(name)} e em ${file}`);
      seen.set(name, file);
    }
  }
});
