"use strict";
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const percent = (v) => `${v}%`;
const signed = (v) => `${v > 0 ? "+" : ""}${v} dB`;
const orOff = (v) => (v === 0 ? "Desligado" : `${v}%`);
const sliders = {
  noise: { start: 80, show: (v) => (v === 0 ? "Desligada" : `${v}%`) },
  gain: { start: 0, show: signed },
  gate: { start: -81, show: (v) => (v < -80 ? "Desligado" : `${v} dB`) },
  focus: { start: 60, show: percent },
  bass: { start: 0, show: signed },
  presence: { start: 0, show: signed },
  air: { start: 0, show: signed },
  comp: { start: 0, show: orOff },
  deess: { start: 0, show: orOff },
  intensity: { start: 50, show: percent },
};
const switches = ["focusOn", "autoLevel", "lowCut"];
const onByDefault = ["autoLevel"];

// What a preset sets. Devices, volume and the gate are never touched.
const clean = { noise: 80, lowCut: false, bass: 0, presence: 0, air: 0, comp: 0, deess: 0, effect: "nenhum" };
const fun = (effect) => ({ noise: 80, lowCut: true, bass: 0, presence: 0, air: 0, comp: 30, deess: 0, effect, intensity: 50 });
const presets = {
  talk: [
    ["natural", "clean", "Só limpar", "Tira o ruído e mais nada", { ...clean, focusOn: false }],
    ["reuniao", "meet", "Reunião", "Clara, sem a conversa da sala", { ...clean, noise: 90, focusOn: true, focus: 60, lowCut: true, presence: 2, comp: 40, deess: 30 }],
    ["jogo", "game", "Jogo", "Forte e sem teclado", { ...clean, noise: 100, focusOn: true, focus: 70, lowCut: true, presence: 3, comp: 60, deess: 20 }],
    ["podcast", "pod", "Podcast", "Cheia, de estúdio", { ...clean, noise: 60, focusOn: false, lowCut: true, bass: 2, presence: 2, air: 2, comp: 50, deess: 50 }],
  ],
  play: [
    ["grave", "deep", "Voz grave", "Mais encorpada", fun("grave")],
    ["agudo", "high", "Voz aguda", "Mais fina", fun("agudo")],
    ["robo", "robot", "Robô", "Metálica", fun("robo")],
    ["radio", "radio", "Rádio", "Telefone antigo", fun("radio")],
    ["caverna", "cave", "Caverna", "Eco e sala grande", fun("caverna")],
    ["monstro", "monster", "Monstro", "Bem grave e rouca", fun("monstro")],
    ["sussurro", "whisper", "Sussurro", "Só o sopro", fun("sussurro")],
  ],
};
// Each preset lights the stage with its own color.
const hues = { natural: 182, reuniao: 225, jogo: 25, podcast: 72, grave: 268, agudo: 350, robo: 205, radio: 52, caverna: 300, monstro: 142, sussurro: 245 };
const tint = (id) => (id in hues ? `oklch(0.8 0.13 ${hues[id]})` : "");
const byId = Object.fromEntries(Object.values(presets).flat().map((p) => [p[0], p]));
const effectNames = { grave: "Voz grave", agudo: "Voz aguda", robo: "Robô", radio: "Rádio", caverna: "Caverna", monstro: "Monstro", sussurro: "Sussurro" };

let saved = {};
try {
  saved = JSON.parse(localStorage.getItem("vozen")) || {};
} catch {
  // A damaged entry only means starting from the defaults.
}
const save = (key, value) => {
  saved[key] = value;
  localStorage.setItem("vozen", JSON.stringify(saved));
};

let running = false;
let busy = false;
let before = false;
let voiceUntil = 0;
let gaps = 0;
let gapsUntil = 0;
let heardAt = 0;
let startedAt = 0;
let muted = false;
let delayMs = 0;
let calibrating = false;
let phonesOpen = null;
let session = 0;

function tell(state, detail, bad = false) {
  if ($("state").textContent !== state) $("state").textContent = state;
  if ($("detail").textContent !== detail) $("detail").textContent = detail;
  document.body.classList.toggle("bad", bad);
}
const idle = () => tell("Desligado", "Clique em Ligar para começar");

const value = (id) => Number($(id).value);

function settings() {
  const gate = value("gate");
  return {
    gain: value("gain"),
    auto_level: $("autoLevel").checked,
    noise: value("noise") / 100,
    gate: gate < -80 ? null : gate,
    bypass: before,
    focus: $("focusOn").checked ? value("focus") / 100 : 0,
    voice_ref: saved.voiceRef ?? null,
    low_cut: $("lowCut").checked,
    tone: [value("bass"), value("presence"), value("air")],
    deess: value("deess") / 100,
    compressor: value("comp") / 100,
    effect: saved.effect ?? "nenhum",
    intensity: value("intensity") / 100,
    monitor: $("monitor").checked,
  };
}

const apply = () => invoke("apply", { settings: settings() });

function paint(id) {
  const el = $(id);
  const text = sliders[id].show(Number(el.value));
  $(`${id}-out`).textContent = text;
  el.setAttribute("aria-valuetext", text);
  el.style.setProperty("--fill", `${((el.value - el.min) / (el.max - el.min)) * 100}%`);
}

function paintState() {
  $("focus").disabled = !$("focusOn").checked;
  const effect = saved.effect ?? "nenhum";
  $("intensity-box").hidden = effect === "nenhum";
  $("intensity-label").textContent = `Intensidade: ${effectNames[effect] ?? ""}`;
  for (const card of document.querySelectorAll(".preset")) {
    card.setAttribute("aria-pressed", card.dataset.id === saved.preset);
  }
  const picked = byId[saved.preset];
  window.familia?.palco?.(before ? "Sem tratamento" : (picked?.[2] ?? "Sua voz"), before ? "Como o microfone ouve" : (picked?.[3] ?? "Escolha um jeito de falar"), before ? "" : tint(saved.preset));
  $("before").setAttribute("aria-pressed", before);
  $("after").setAttribute("aria-pressed", !before);
  $("forget").hidden = saved.voiceRef == null;
  if (!calibrating) {
    $("calib-text").textContent =
      saved.voiceRef != null
        ? "Calibrado. Refaça se mudar o microfone de lugar."
        : "Sem calibrar, o Vozen vai aprendendo enquanto você fala.";
  }
  $("latency").textContent = running && delayMs ? `Atraso: ${Math.round((delayMs + lastEffectMs) / 5) * 5} ms` : "";
  $("mute").disabled = !running;
  $("mute").setAttribute("aria-pressed", muted);
  $("mute").textContent = muted ? "Voltar a falar" : "Calar";
}

function pickPreset([id, , , , values]) {
  for (const [key, v] of Object.entries(values)) {
    if (key === "effect") continue;
    if (switches.includes(key)) $(key).checked = v;
    else {
      $(key).value = v;
      paint(key);
    }
    save(key, v);
  }
  save("effect", values.effect);
  save("preset", id);
  paintState();
  apply();
}

function buildPresets() {
  for (const [group, list] of Object.entries(presets)) {
    for (const preset of list) {
      const [id, icon, name, note] = preset;
      const card = document.createElement("button");
      card.type = "button";
      card.className = "preset";
      card.dataset.id = id;
      card.style.setProperty("--cor", tint(id));
      card.innerHTML = `<svg aria-hidden="true"><use href="#i-${icon}"/></svg><span>${name}</span><small>${note}</small>`;
      card.addEventListener("click", () => pickPreset(preset));
      $(group).append(card);
    }
  }
}

function fill(select, names, wanted, emptyText, skip = () => false) {
  // Skipped names keep the others' numbers: the engine opens devices by position.
  const options = names.map((name, i) => new Option(name, i)).filter((o) => !skip(o.textContent));
  if (wanted < 0 || emptyText) {
    const empty = new Option(emptyText ?? (options.length ? "Escolha" : "Nenhum dispositivo encontrado"), "");
    empty.disabled = !emptyText;
    options.unshift(empty);
  }
  select.replaceChildren(...options);
  select.value = wanted < 0 ? "" : String(wanted);
}

const chosen = (id) => {
  const option = $(id).selectedOptions[0];
  return option && option.value !== "" ? { index: Number(option.value), name: option.textContent } : null;
};

// The far end of the cable carries what the Vozen sends: as a microphone it is always silent.
const isCableEnd = (name) => /^CABLE Out(put)?\b/i.test(name);
const wears = (name) => /fone|head|ear|buds/i.test(name ?? "");

/** Says, next to the phones, whether the voice is coming out there and why not. */
function explainPhones() {
  const phones = chosen("phones");
  const same = phones !== null && phones.index === chosen("output")?.index;
  const on = $("monitor").checked;
  $("hear").hidden = !phones || same || on;
  $("phones-hint").textContent = !phones
    ? "Escolha o fone para ouvir os sons e a sua voz."
    : same
      ? "Os outros não vão ouvir: Enviar para também está neste fone. Troque para CABLE Input."
      : on
        ? running
          ? "Sua voz está saindo aqui."
          : "Sua voz sai aqui quando você ligar."
        : "Só os sons saem aqui. Sua voz está desligada no fone.";
}

function hear(on) {
  $("monitor").checked = on;
  save("hear", on);
  explainPhones();
  apply();
}

let cable = null;
let cableOff = false;
let cableManual = false;
function explainOutput() {
  $("cable").hidden = cable !== null || cableOff;
  $("cable-off").hidden = !cableOff || cableManual;
  $("cable-manual").hidden = !cableOff || !cableManual;
  const out = $("output").value;
  const isCable = cable !== null && out === String(cable);
  $("hint").hidden = out === "" || (cable === null && !running);
  $("hint").textContent = isCable
    ? "No Discord, no jogo ou na reunião, escolha CABLE Output como microfone."
    : "Só você ouve nesta saída. Para o Discord ou o jogo, envie para CABLE Input.";
  explainPhones();
}

function uniqueIndex(names, name) {
  const i = names.indexOf(name);
  return i === names.lastIndexOf(name) ? i : -1;
}

function remember(id, name) {
  const names = Array.from($(id).options, (o) => o.textContent);
  save(id, uniqueIndex(names, name) < 0 ? null : name);
}

async function refresh() {
  try {
    const list = await invoke("list_devices");
    cable = list.cable;
    cableOff = Boolean(list.cable_off);
    if (!cableOff) cableManual = false;
    $("silent").hidden = !list.cable_is_default;
    // Without a usable choice, start from the microphone Windows already uses.
    const usable = saved.input != null && !isCableEnd(saved.input) && list.inputs.includes(saved.input);
    const mic = usable ? saved.input : saved.input === null ? null : list.default_input;
    const known = mic != null && !isCableEnd(mic) ? uniqueIndex(list.inputs, mic) : -1;
    fill($("input"), list.inputs, known, undefined, isCableEnd);
    const last = uniqueIndex(list.outputs, saved.output);
    // null marks a manual choice with an ambiguous name.
    const suggest = saved.output !== null && !list.outputs.includes(saved.output) && cable !== null;
    fill($("output"), list.outputs, suggest ? uniqueIndex(list.outputs, list.outputs[cable]) : last);
    // Until the user chooses, the phones are where Windows plays everything else.
    const usual = list.default_output == null || list.default_output === cable ? -1 : list.default_output;
    fill($("phones"), list.outputs, saved.phones === undefined ? usual : uniqueIndex(list.outputs, saved.phones), "Nenhum");
    if (!running) $("monitor").checked = saved.hear === true && wears(chosen("phones")?.name);
    if (!running) idle();
  } catch (e) {
    tell("Sem dispositivos", String(e), true);
  }
  explainOutput();
}

function show(on) {
  running = on;
  document.body.classList.toggle("on", on);
  $("take").disabled = !on;
  tape(taking());
  window.familia?.bandeja?.(`Vozen: ${on ? "ligado" : "desligado"}`);
  $("power").setAttribute("aria-pressed", on);
  $("power-label").textContent = on ? "Desligar" : "Ligar";
  for (const id of ["input", "output", "refresh"]) $(id).disabled = on;
  if (!on) {
    level("in", -180, true);
    level("out", -180, true);
    history.length = 0;
    draw();
    chips(false, 0);
    lastEffectMs = delayMs = 0;
    muted = false;
    calibrating = false;
    window.vozen.playing?.([], false);
    $("calibrate").disabled = false;
    $("calib-bar").hidden = true;
    paintState();
  }
  explainOutput();
}

const held = { in: -180, out: -180 };
function level(side, db, off = false) {
  // Falls 1.5 dB per reading, so a short peak can still be read.
  held[side] = off ? -180 : Math.max(db, held[side] - 1.5);
  const v = held[side];
  const bar = $(`${side}-bar`);
  bar.style.transform = `scaleX(${Math.min(1, Math.max(0, (v + 60) / 60))})`;
  bar.classList.toggle("hot", side === "in" && v > -3);
  $(`${side}-db`).textContent = v < -60 ? "–" : `${Math.round(v)} dB`;
}

// The last few seconds, one bar per reading: grey is what came in, color is what went out.
const history = [];
function draw() {
  const canvas = $("scope");
  const ratio = window.devicePixelRatio || 1;
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (canvas.width !== Math.round(w * ratio) || canvas.height !== Math.round(h * ratio)) {
    canvas.width = Math.round(w * ratio);
    canvas.height = Math.round(h * ratio);
  }
  const g = canvas.getContext("2d");
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.clearRect(0, 0, w, h);
  const style = getComputedStyle(document.documentElement);
  const color = (name) => style.getPropertyValue(name);
  g.fillStyle = color("--line");
  g.fillRect(12, h / 2, w - 24, 1);
  const step = 7;
  const bar = (x, wide, tall) => {
    g.beginPath();
    g.roundRect(x, h / 2 - tall, wide, tall * 2 + 1, wide / 2);
    g.fill();
  };
  const count = Math.floor((w - 24) / step);
  // Curved, so the difference between soft and loud is easy to see.
  const size = (db) => Math.min(1, Math.max(0, (db + 60) / 57)) ** 1.8 * (h / 2 - 10);
  history.slice(-count).forEach(([input, output], i, shown) => {
    const x = w - 12 - (shown.length - i) * step;
    g.fillStyle = color("--groove");
    bar(x, 5, size(input));
    g.fillStyle = color(before ? "--soft" : "--tom");
    bar(x + 1, 3, size(output));
  });
}

function chips(voice, focusDb) {
  $("voice-chip").textContent = voice ? "Ouvindo voz" : "Sem voz";
  $("voice-chip").classList.toggle("live", voice);
  const cutting = focusDb < -3;
  $("focus-chip").hidden = !running || !$("focusOn").checked || before;
  $("focus-chip").textContent = cutting ? `Foco: baixando ${Math.round(-focusDb)} dB` : "Foco: voz liberada";
  $("focus-chip").classList.toggle("live", cutting);
}

function calibration(l) {
  if (!calibrating) return;
  const left = l.calibration_left;
  $("calib-bar").hidden = left === 0;
  if (left > 0) {
    $("calib-bar").querySelector("b").style.transform = `scaleX(${1 - left / 500})`;
    $("calib-bar").querySelector("output").textContent = `${Math.ceil(left / 100)} s`;
    return;
  }
  calibrating = false;
  $("calibrate").disabled = false;
  if (l.calibration_ok && l.voice_ref != null) save("voiceRef", l.voice_ref);
  paintState();
  if (!l.calibration_ok) $("calib-text").textContent = "Não ouvi voz suficiente. Tente de novo, falando sem parar.";
  apply();
}

let lastEffectMs = 0;
async function watch(id) {
  if (!running || id !== session) return;
  const now = performance.now();
  const l = await invoke("levels");
  if (!running || id !== session) return;
  if (!l || !l.alive) {
    await exclusive(async () => {
      await stop();
      await refresh();
      tell("Parou", "O microfone ou a saída foi desconectado. Confira e ligue de novo.", true);
    });
    return;
  }
  if (l.monitor_failed && phonesOpen !== null) {
    $("monitor").checked = false;
    phonesOpen = null;
    explainPhones();
    apply();
  }
  window.vozen.playing?.(l.playing ?? [], l.paused);
  level("in", l.input);
  level("out", l.output);
  history.push([l.input, l.output]);
  if (history.length > 400) history.shift();
  draw();
  if (l.voice >= 0.5) voiceUntil = now + 400;
  chips(now < voiceUntil, l.focus_db);
  calibration(l);
  if (Math.abs(l.effect_ms - lastEffectMs) >= 3 || Math.abs(l.delay_ms - delayMs) >= 5 || l.muted !== muted) {
    lastEffectMs = l.effect_ms;
    delayMs = l.delay_ms;
    muted = l.muted;
    paintState();
  }
  // Devices stumble while they open: a gap in the first moments is not worth a warning.
  if (l.gaps > gaps && now - startedAt > 1500) gapsUntil = now + 4000;
  gaps = l.gaps;
  // Even a quiet room gives a real microphone some hiss: digital silence means the wrong one.
  if (l.input > -90) heardAt = now;
  const state = muted ? "Microfone calado" : before ? "Som original" : "Ligado";
  if (now < gapsUntil) tell(state, "O som falhou. Feche programas pesados se continuar.", true);
  else if (muted) tell(state, "Só os sons saem. Ctrl+Alt+M volta a falar.", true);
  else if (now - heardAt > 4000) tell("Microfone sem som", "Nada chega deste microfone. Confira se ele está mudo ou escolha outro.", true);
  else if (held.in > -3) tell(state, "Sua voz está estourando. Diminua o volume do microfone.", true);
  else if (l.monitor_failed) tell(state, "Retorno desligado. Confira o fone em Aparelhos.", true);
  else if (now < takeNews[1] && takeNews[0]) tell(state, takeNews[0]);
  else if (taking()) tell(state, "Gravando a sua voz e os sons, como os outros ouvem");
  else if ($("monitor").checked && phonesOpen !== null) {
    if (wears(chosen("phones")?.name)) tell(state, before ? "Você está se ouvindo sem tratamento" : "Você está se ouvindo no fone");
    else tell(state, "Você está se ouvindo. Sem fones pode dar apito.", true);
  }
  else tell(state, before ? "Os outros ouvem sua voz sem tratamento" : "Os outros ouvem a voz tratada");
  setTimeout(() => watch(id), 33);
}

async function start() {
  const [input, output, monitor] = [chosen("input"), chosen("output"), chosen("phones")];
  if (!input || !output) {
    tell("Desligado", input ? "Escolha para onde enviar" : "Escolha o microfone", true);
    $(input ? "output" : "input").focus();
    return;
  }
  tell("Ligando", "");
  await apply();
  await invoke("start", { input, output, monitor });
  phonesOpen = monitor?.index ?? null;
  try {
    remember("input", input.name);
    remember("output", output.name);
  } catch {
    // A storage failure must not leave the engine running without meters.
  }
  gaps = gapsUntil = voiceUntil = 0;
  startedAt = heardAt = performance.now();
  show(true);
  watch(++session);
}

/* ---------- session recording: what the others hear, to a file ---------- */

let takeTimer = 0;
let takeName = "";
let takeNews = ["", 0];
const taking = () => takeTimer !== 0;

function paintTake(text) {
  $("take").setAttribute("aria-pressed", taking());
  $("take-label").textContent = text;
}

/** The Recording tab lives in gravacoes.js and shows the same state. */
const tape = (live, seconds) => typeof paintTape === "function" && paintTape(live, seconds);

async function startTake() {
  const d = new Date();
  const two = (n) => String(n).padStart(2, "0");
  const day = [d.getFullYear(), two(d.getMonth() + 1), two(d.getDate())].join("-");
  const stamp = `${day} ${two(d.getHours())}-${two(d.getMinutes())}-${two(d.getSeconds())}`;
  await invoke("session_start", { stamp });
  takeName = `Vozen ${stamp}`;
  const show = () => {
    const s = Math.floor((Date.now() - d) / 1000);
    paintTake(`Parar ${Math.floor(s / 60)}:${two(s % 60)}`);
    tape(true, s);
  };
  takeTimer = setInterval(show, 500);
  show();
}

async function endTake() {
  if (!taking()) return;
  clearInterval(takeTimer);
  takeTimer = 0;
  takeName = "";
  paintTake("Gravar");
  tape(false);
  try {
    const file = await invoke("session_end");
    takeNews = [file ? `Gravação salva em Músicas, pasta Vozen: ${file}` : "", performance.now() + 8000];
  } catch (e) {
    takeNews = [String(e), performance.now() + 8000];
  }
  if (typeof loadTakes === "function") await loadTakes();
}

$("take").addEventListener("click", async () => {
  $("take").disabled = true;
  try {
    await (taking() ? endTake() : startTake());
  } catch (e) {
    takeNews = [String(e), performance.now() + 8000];
  }
  $("take").disabled = !running;
});

async function stop() {
  session++;
  const recorded = taking();
  await endTake();
  await invoke("stop");
  show(false);
  idle();
  if (recorded) tell("Desligado", takeNews[0]);
  if (devicesPending) {
    devicesPending = false;
    await refresh();
  }
}

/** Runs one start or stop at a time and reports what went wrong. */
async function exclusive(task) {
  if (busy) return;
  busy = true;
  try {
    await task();
  } catch (e) {
    show(false);
    tell("Não ligou", String(e), true);
  } finally {
    busy = false;
  }
}

// The phones are opened together with the microphone, so changing them restarts.
async function reopen() {
  if (!running || (chosen("phones")?.index ?? null) === phonesOpen) return;
  await exclusive(async () => {
    await stop();
    await start();
  });
}

async function enableCable() {
  $("enable-cable").disabled = true;
  tell("Ativando o cabo", "");
  try {
    await invoke("enable_cable");
    await refresh();
    if (!cableOff) tell("Cabo ativado", "Agora é só clicar em Ligar.");
  } catch (e) {
    cableManual = true;
    explainOutput();
    tell("O cabo continua desativado", String(e), true);
  }
  $("enable-cable").disabled = false;
}

async function offerCable() {
  if (!(await invoke("cable_bundled").catch(() => false))) return;
  $("install-cable").hidden = false;
  $("cable-steps").textContent = "Ele vem junto do Vozen. O Windows vai pedir sua permissão e abrir o instalador da VB-Audio.";
}

async function installCable() {
  $("install-cable").disabled = true;
  try {
    await invoke("install_cable");
    $("cable-steps").textContent = "Na janela da VB-Audio, clique em Install Driver. Depois, reinicie o computador.";
    tell("Instalador do VB-CABLE aberto", "Ao terminar, reinicie o computador.");
  } catch (e) {
    tell("O VB-CABLE não foi instalado", String(e), true);
  }
  $("install-cable").disabled = false;
}

// Called by the app when Windows adds, removes, turns on or turns off a device.
let devicesPending = false;
window.vozen = {
  async devicesChanged() {
    devicesPending = running || busy;
    if (!devicesPending) await refresh();
  },
};

async function shortcuts() {
  const prefs = familia.prefs();
  for (const [which, on] of [["mute", prefs.atalhoCalar], ["stop", prefs.atalhoParar]]) {
    try {
      await invoke("app_shortcut", { which, on: on !== false });
    } catch (e) {
      tell($("state").textContent, String(e), true);
    }
  }
}

buildPresets();
for (const id of Object.keys(sliders)) {
  $(id).value = saved[id] ?? sliders[id].start;
  paint(id);
  $(id).addEventListener("input", () => {
    paint(id);
    save(id, value(id));
    if (id !== "intensity" && id !== "gain" && id !== "gate") save("preset", null);
    paintState();
    apply();
  });
}
for (const id of switches) {
  $(id).checked = saved[id] ?? onByDefault.includes(id);
  $(id).addEventListener("change", () => {
    save(id, $(id).checked);
    if (id !== "autoLevel") save("preset", null);
    paintState();
    apply();
  });
}
for (const id of ["input", "output", "phones"]) {
  $(id).addEventListener("change", () => {
    remember(id, chosen(id)?.name ?? null);
    // Picking headphones is asking to hear yourself; speakers could whistle, so they wait.
    if (id === "phones" && wears(chosen(id)?.name) && chosen(id).index !== chosen("output")?.index) hear(true);
    explainOutput();
    if (id === "phones") reopen();
  });
}
// Remembered only for headphones: on speakers it always starts off, to avoid a surprise whistle.
$("monitor").addEventListener("change", () => {
  if ($("monitor").checked && !chosen("phones")) {
    $("monitor").checked = false;
    tell($("state").textContent, "Escolha primeiro o fone, em Aparelhos.", true);
    $("phones").focus();
    return;
  }
  if ($("monitor").checked && chosen("phones").index === chosen("output")?.index) {
    $("monitor").checked = false;
    tell($("state").textContent, "Sua voz já sai nesse fone, pela opção Enviar para.", true);
    return;
  }
  hear($("monitor").checked);
  reopen();
});
$("hear").addEventListener("click", () => {
  hear(true);
  reopen();
});
for (const [id, original] of [["before", true], ["after", false]]) {
  $(id).addEventListener("click", () => {
    before = original;
    paintState();
    apply();
  });
}
$("calibrate").addEventListener("click", async () => {
  if (!running) {
    $("calib-text").textContent = "Ligue primeiro. Depois clique aqui e fale por 5 segundos.";
    return;
  }
  calibrating = true;
  $("calibrate").disabled = true;
  $("calib-text").textContent = "Fale do seu jeito normal, sem parar, até a barra encher.";
  await invoke("calibrate");
});
$("forget").addEventListener("click", () => {
  delete saved.voiceRef;
  localStorage.setItem("vozen", JSON.stringify(saved));
  paintState();
  apply();
});
$("mute").addEventListener("click", () => invoke("mute", { on: !muted }));
$("refresh").addEventListener("click", refresh);
$("sound").addEventListener("click", () => invoke("sound_settings", { classic: false }));
$("sound-panel").addEventListener("click", () => invoke("sound_settings", { classic: true }));
$("enable-cable").addEventListener("click", enableCable);
$("install-cable").addEventListener("click", installCable);
$("cable-site").addEventListener("click", () => invoke("cable_site").catch((e) => tell("O site não abriu", String(e), true)));
offerCable();
// Back from the Windows sound page: the notice goes away by itself.
window.addEventListener("focus", () => !running && !busy && !$("silent").hidden && refresh());
$("power").addEventListener("click", () => exclusive(running ? stop : start));
window.addEventListener("resize", draw);
familia.iniciar({
  nome: "Vozen",
  grupos: [
    {
      titulo: "Atalhos",
      itens: [
        { tipo: "chave", chave: "atalhoCalar", nome: "Calar com Ctrl+Alt+M", dica: "Funciona com o jogo ou a chamada na frente", padrao: true, ao: shortcuts },
        { tipo: "chave", chave: "atalhoParar", nome: "Parar os sons com Ctrl+Alt+P", dica: "O atalho de cada som fica na edição dele", padrao: true, ao: shortcuts },
      ],
    },
    {
      titulo: "Ao abrir",
      itens: [{ tipo: "chave", chave: "ligarAoAbrir", nome: "Ligar a voz sozinho", dica: "Usa o último microfone e a última saída" }],
    },
  ],
  restaurar: {
    dica: "Apaga ajustes, aparelhos escolhidos e a calibração. Seus sons ficam.",
    ao: () => invoke("stop"),
  },
});
paintState();
draw();
// A page reload leaves the engine running with a window that says it is off.
invoke("stop")
  .then(refresh)
  .then(shortcuts)
  .then(() => {
    // Only with devices chosen before: never sends the voice to a guessed output.
    const known = saved.input && saved.output && chosen("input")?.name === saved.input && chosen("output")?.name === saved.output;
    if (familia.prefs().ligarAoAbrir && known) exclusive(start);
  });
