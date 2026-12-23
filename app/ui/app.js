"use strict";
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const body = document.body;

const sliders = {
  noise: { start: 80, show: (v) => (v === 0 ? "Desligada" : `${v}%`) },
  gain: { start: 0, show: (v) => `${v > 0 ? "+" : ""}${v} dB` },
  gate: { start: -81, show: (v) => (v < -80 ? "Desligado" : `${v} dB`) },
};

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
let voiceUntil = 0;
let gaps = 0;
let gapsUntil = 0;

function tell(state, detail, bad = false) {
  if ($("state").textContent !== state) $("state").textContent = state;
  if ($("detail").textContent !== detail) $("detail").textContent = detail;
  body.classList.toggle("bad", bad);
}

function apply() {
  body.classList.toggle("raw", $("bypass").checked);
  const gate = Number($("gate").value);
  return invoke("apply", {
    settings: {
      gain: Number($("gain").value),
      noise: Number($("noise").value) / 100,
      gate: gate < -80 ? null : gate,
      bypass: $("bypass").checked,
    },
  });
}

function paint(id) {
  const el = $(id);
  const text = sliders[id].show(Number(el.value));
  $(`${id}-out`).textContent = text;
  el.setAttribute("aria-valuetext", text);
  el.style.setProperty("--fill", `${((el.value - el.min) / (el.max - el.min)) * 100}%`);
}

function fill(select, names, wanted) {
  const options = names.map((name, i) => new Option(name, i));
  if (wanted < 0) {
    const empty = new Option(names.length ? "Escolha" : "Nenhum dispositivo encontrado", "");
    empty.disabled = true;
    options.unshift(empty);
  }
  select.replaceChildren(...options);
  select.value = wanted < 0 ? "" : String(wanted);
}

let cable = null;
function explainOutput() {
  $("cable").hidden = cable !== null;
  const chosen = $("output").value;
  const isCable = cable !== null && chosen === String(cable);
  $("hint").hidden = chosen === "" || (cable === null && !running);
  $("hint").textContent = isCable
    ? "No Discord, no jogo ou na reunião, escolha CABLE Output como microfone."
    : "Você vai ouvir a própria voz nesta saída. Use fones para não dar microfonia.";
}

async function refresh() {
  try {
    const list = await invoke("list_devices");
    cable = list.cable;
    fill($("input"), list.inputs, list.inputs.indexOf(saved.input));
    const last = list.outputs.indexOf(saved.output);
    fill($("output"), list.outputs, last < 0 && cable !== null ? cable : last);
    if (!running) tell("Desligado", "Clique no centro para começar");
  } catch (e) {
    tell("Sem dispositivos", String(e), true);
  }
  explainOutput();
}

function show(on) {
  running = on;
  body.classList.toggle("on", on);
  $("power").setAttribute("aria-pressed", on);
  $("power-label").textContent = on ? "Desligar" : "Ligar";
  for (const id of ["input", "output", "refresh"]) $(id).disabled = on;
  if (!on) {
    level("in", -180, true);
    level("out", -180, true);
    body.style.setProperty("--level", 0);
  }
  explainOutput();
}

const held = { in: -180, out: -180 };
function level(side, db, off = false) {
  // Falls 1.5 dB per reading, so a short peak can still be read.
  held[side] = off ? -180 : Math.max(db, held[side] - 1.5);
  const value = held[side];
  const bar = $(`${side}-bar`);
  bar.style.transform = `scaleX(${Math.min(1, Math.max(0, (value + 60) / 60))})`;
  bar.classList.toggle("hot", side === "in" && value > -3);
  $(`${side}-db`).textContent = value < -60 ? "–" : `${Math.round(value)} dB`;
}

async function watch() {
  if (!running) return;
  const now = performance.now();
  const l = await invoke("levels");
  if (!running) return;
  if (!l || !l.alive) {
    await invoke("stop");
    show(false);
    await refresh();
    tell("Parou", "O microfone ou a saída foi desconectado. Confira e ligue de novo.", true);
    return;
  }
  level("in", l.input);
  level("out", l.output);
  body.style.setProperty("--level", Math.min(1, Math.max(0, (held.out + 50) / 50)).toFixed(3));
  if (l.voice >= 0.5) voiceUntil = now + 400;
  if (l.gaps > gaps) gapsUntil = now + 4000;
  gaps = l.gaps;
  const state = $("bypass").checked ? "Som original" : now < voiceUntil ? "Voz" : "Ligado";
  if (now < gapsUntil) tell(state, "O som falhou. Feche programas pesados se continuar.", true);
  else if (held.in > -3) tell(state, "Sua voz está estourando. Diminua o volume do microfone.", true);
  else tell(state, "Clique no centro para desligar");
  setTimeout(watch, 33);
}

async function toggle() {
  if (busy) return;
  busy = true;
  try {
    if (running) {
      await invoke("stop");
      show(false);
      tell("Desligado", "Clique no centro para começar");
      return;
    }
    const pick = (id) => {
      const option = $(id).selectedOptions[0];
      return option && option.value !== "" && { index: Number(option.value), name: option.textContent };
    };
    const [input, output] = [pick("input"), pick("output")];
    if (!input || !output) {
      tell("Desligado", input ? "Escolha para onde enviar" : "Escolha o microfone", true);
      $(input ? "output" : "input").focus();
      return;
    }
    tell("Ligando", "");
    await apply();
    await invoke("start", { input, output });
    gaps = gapsUntil = voiceUntil = 0;
    show(true);
    watch();
  } catch (e) {
    show(false);
    tell("Não ligou", String(e), true);
  } finally {
    busy = false;
  }
}

for (const id of Object.keys(sliders)) {
  $(id).value = saved[id] ?? sliders[id].start;
  paint(id);
  $(id).addEventListener("input", () => {
    paint(id);
    save(id, Number($(id).value));
    apply();
  });
}
for (const id of ["input", "output"]) {
  $(id).addEventListener("change", () => {
    save(id, $(id).selectedOptions[0].textContent);
    explainOutput();
  });
}
$("bypass").addEventListener("change", apply);
$("refresh").addEventListener("click", refresh);
$("power").addEventListener("click", toggle);
refresh();
