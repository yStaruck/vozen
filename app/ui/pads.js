"use strict";
// Soundpad view. Loaded after app.js, whose helpers ($, invoke, saved, save, tell, running) it uses.

const padDefaults = { audience: "both", others: 80, me: 50, duck: 0, alone: true, level: true };
const pads = { ...padDefaults, ...saved.pads };
const seconds = (v) => `${v.toFixed(1).replace(".", ",")} s`;
const clock = (v) => (v < 60 ? seconds(v) : `${Math.floor(v / 60)}:${String(Math.floor(v % 60)).padStart(2, "0")}`);
const fold = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

let sounds = [];
let blocked = new Set();
let group = "*";
const cards = new Map();

/* ---------- view ---------- */

function view(name) {
  const is = { voice: "view-voice", pads: "view-pads", takes: "view-takes" };
  document.body.classList.toggle("pads-view", name === "pads");
  document.body.classList.toggle("takes-view", name === "takes");
  for (const [key, id] of Object.entries(is)) $(id).setAttribute("aria-pressed", key === name);
  save("view", name);
  if (name === "voice") draw();
  if (name === "takes") loadTakes();
}
$("view-voice").addEventListener("click", () => view("voice"));
$("view-pads").addEventListener("click", () => view("pads"));
$("view-takes").addEventListener("click", () => view("takes"));

let noteTimer = 0;
function note(text, bad = false) {
  clearTimeout(noteTimer);
  $("pad-note").textContent = text;
  $("pad-note").hidden = !text;
  $("pad-note").classList.toggle("warn", bad);
  if (text) noteTimer = setTimeout(() => note(""), bad ? 9000 : 5000);
}

/* ---------- options ---------- */

const padSliders = {
  others: percent,
  me: percent,
  duck: (v) => (v === 0 ? "Desligado" : `−${v} dB`),
};

function sendOptions() {
  save("pads", { audience: pads.audience, others: pads.others, me: pads.me, duck: pads.duck, alone: pads.alone, level: pads.level });
  return invoke("pads_options", {
    options: { audience: pads.audience, others: pads.others / 100, me: pads.me / 100, duck_db: pads.duck, alone: pads.alone, level: pads.level },
  });
}

function fillSlider(el, out, text) {
  out.textContent = text;
  el.setAttribute("aria-valuetext", text);
  el.style.setProperty("--fill", `${((el.value - el.min) / (el.max - el.min)) * 100}%`);
}

function paintOptions() {
  for (const [key, show] of Object.entries(padSliders)) {
    $(`pad-${key}`).value = pads[key];
    fillSlider($(`pad-${key}`), $(`pad-${key}-out`), show(pads[key]));
  }
  for (const b of $("pad-audience").children) b.setAttribute("aria-pressed", b.dataset.value === pads.audience);
  $("pad-others").disabled = pads.audience === "me";
  $("pad-me").disabled = pads.audience === "others";
  $("pad-duck").disabled = pads.audience === "me";
}

for (const key of Object.keys(padSliders)) {
  $(`pad-${key}`).addEventListener("input", () => {
    pads[key] = Number($(`pad-${key}`).value);
    paintOptions();
    sendOptions();
  });
}
for (const key of ["alone", "level"]) {
  $(`pad-${key}`).checked = pads[key];
  $(`pad-${key}`).addEventListener("change", () => {
    pads[key] = $(`pad-${key}`).checked;
    sendOptions();
  });
}
$("pad-audience").addEventListener("click", (e) => {
  if (!e.target.dataset.value) return;
  pads.audience = e.target.dataset.value;
  paintOptions();
  sendOptions();
});

/* ---------- shortcuts ---------- */

const keyNames = {
  Digit: "", Key: "", Numpad: "Num ", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Space: "Espaço",
  Insert: "Insert", Backquote: "'", Minus: "-", Equal: "=", Comma: ",", Period: ".", Semicolon: ";", Slash: "/", IntlBackslash: "\\",
};
const keyLabel = (key) =>
  key
    .split("+")
    .map((part) => {
      const [, kind, rest] = part.match(/^(Digit|Key|Numpad)(.+)$/) ?? [];
      return kind ? keyNames[kind] + rest : (keyNames[part] ?? part);
    })
    .join("+");

function keyFrom(e) {
  if (["Control", "Alt", "AltGraph", "Shift", "Meta"].includes(e.key)) return null;
  const mods = [["Ctrl", e.ctrlKey], ["Alt", e.altKey], ["Shift", e.shiftKey], ["Super", e.metaKey]];
  return [...mods.filter(([, on]) => on).map(([name]) => name), e.code].join("+");
}

/* ---------- list ---------- */

const svg = (tag, props) => {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(props)) node.setAttribute(k, v);
  return node;
};

/** The sound itself is the picture: grey outline, in color as far as it has played. */
function outline(levels) {
  const top = Math.max(24, ...levels);
  const d = levels.map((v, i) => {
    const h = Math.max(0.6, (v / top) * 11);
    return `M${i * 2.5 + 1} ${(12 - h).toFixed(1)}V${(12 + h).toFixed(1)}`;
  });
  const box = svg("svg", { viewBox: `0 0 ${Math.max(1, levels.length) * 2.5} 24`, preserveAspectRatio: "none", "aria-hidden": "true" });
  box.append(svg("path", { d: d.join("") }), svg("path", { d: d.join(""), class: "played" }));
  return box;
}

function button(name, label, path) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = `icone ${name}`;
  b.setAttribute("aria-label", label);
  b.title = label;
  const box = svg("svg", { viewBox: "0 0 24 24", "aria-hidden": "true" });
  box.append(svg("path", { d: path }));
  b.append(box);
  return b;
}

function card(sound) {
  const box = document.createElement("div");
  box.className = "tile";
  const play = document.createElement("button");
  play.type = "button";
  play.className = "tile-play";
  const name = document.createElement("span");
  name.className = "tile-name";
  name.textContent = sound.name;
  const info = document.createElement("span");
  info.className = "tile-info";
  info.textContent = clock(sound.end - sound.start) + (sound.repeat ? " ↻" : "");
  if (sound.hotkey) {
    const key = document.createElement("kbd");
    key.textContent = keyLabel(sound.hotkey);
    if (blocked.has(sound.id)) {
      key.className = "warn";
      key.title = "Outro programa está usando este atalho";
    }
    info.append(key);
  }
  play.append(outline(sound.outline), name, info);
  play.addEventListener("click", () => playSound(sound));
  const star = button("tile-star", "Favorito", "M12 4l2.4 5 5.5.7-4 3.8 1 5.5-4.9-2.7-4.9 2.7 1-5.5-4-3.8L9.6 9Z");
  star.setAttribute("aria-pressed", sound.favorite);
  star.addEventListener("click", () => change(sound, { favorite: !sound.favorite }));
  const edit = button("tile-edit", `Editar ${sound.name}`, "M4 20h4L19 9l-4-4L4 16ZM13 7l4 4");
  edit.addEventListener("click", () => openEditor(sound.id));
  box.append(play, star, edit);
  cards.set(sound.id, box);
  return box;
}

const groupsOf = () => [...new Set(sounds.map((s) => s.category).filter(Boolean))].sort((a, b) => a.localeCompare(b, "pt-BR"));

function paintList() {
  const names = groupsOf();
  if (!["*", "+", ""].includes(group) && !names.includes(group)) group = "*";
  const count = (id) => sounds.filter((s) => inGroup(s, id)).length;
  const loose = count("");
  const all = [["*", "Todos"], ["+", "Favoritos"], ...names.map((n) => [n, n]), ...(loose && names.length ? [["", "Sem categoria"]] : [])];
  $("pad-groups").replaceChildren(
    ...all.map(([id, text]) => {
      const b = document.createElement("button");
      b.type = "button";
      const label = document.createElement("span");
      label.textContent = text;
      const total = document.createElement("small");
      total.textContent = count(id);
      b.append(label, total);
      b.setAttribute("aria-pressed", id === group);
      b.addEventListener("click", () => {
        group = id;
        paintList();
      });
      return b;
    }),
  );
  $("pad-categories").replaceChildren(...names.map((n) => new Option(n, n)));

  const wanted = fold($("pad-search").value.trim());
  const found = sounds
    .filter((s) => (wanted ? fold(`${s.name} ${s.category}`).includes(wanted) : inGroup(s, group)))
    .sort((a, b) => b.favorite - a.favorite || a.name.localeCompare(b.name, "pt-BR", { numeric: true }));
  cards.clear();
  $("pad-grid").replaceChildren(...found.map(card));
  $("pad-empty").hidden = found.length > 0;
  $("pad-empty").textContent = wanted
    ? "Nenhum som com esse nome."
    : sounds.length
      ? group === "+" ? "Marque a estrela de um som para ele aparecer aqui." : "Nada nesta categoria."
      : "Arraste sons para cá ou clique em Adicionar.";
  paintPlaying(true);
}
const inGroup = (s, id) => id === "*" || (id === "+" ? s.favorite : s.category === id);

async function loadSounds() {
  const list = await invoke("pads_list");
  sounds = list?.sounds ?? [];
  blocked = new Set(list?.blocked);
  paintList();
}

async function change(sound, values) {
  try {
    const stored = await invoke("pads_update", { sound: { ...sound, ...values } });
    sounds = sounds.map((s) => (s.id === stored.id ? stored : s));
    if ("hotkey" in values) blocked.delete(stored.id);
    paintList();
    return stored;
  } catch (e) {
    note(String(e), true);
    throw e;
  }
}

function added(result) {
  const { added: news, failed } = result;
  if (news.length) {
    sounds.push(...news);
    group = news[0].category && news.every((s) => s.category === news[0].category) ? news[0].category : "*";
    $("pad-search").value = "";
    paintList();
    cards.get(news[0].id)?.scrollIntoView({ block: "nearest" });
  }
  if (failed.length) {
    const [name, why] = failed[0];
    note(`${name}: ${why}${failed.length > 1 ? ` Outros ${failed.length - 1} também não entraram.` : ""}`, true);
  } else if (news.length) note(news.length === 1 ? "Som adicionado." : `${news.length} sons adicionados.`);
}

$("pad-search").addEventListener("input", paintList);
$("pad-add").addEventListener("click", async () => {
  $("pad-add").disabled = true;
  try {
    added(await invoke("pads_pick"));
  } catch (e) {
    note(String(e), true);
  }
  $("pad-add").disabled = false;
});

/* ---------- playing ---------- */

// While Vozen is off, and in the editor, a sound plays only here, by the page itself.
let local = null;
function stopLocal() {
  const old = local;
  local = null;
  if (!old) return;
  old.node.onended = null;
  old.node.stop();
  old.context.close();
  old.done?.();
  paintPlaying();
}

async function playLocal(sound, done) {
  stopLocal();
  const bytes = await invoke("pads_audio", { id: sound.id, start: sound.start, end: sound.end });
  const data = new Int16Array(bytes);
  if (!data.length) return;
  const context = new AudioContext({ sampleRate: 48000 });
  const buffer = context.createBuffer(1, data.length, 48000);
  const into = buffer.getChannelData(0);
  for (let i = 0; i < data.length; i++) into[i] = data[i] / 32768;
  const node = new AudioBufferSourceNode(context, { buffer, loop: sound.repeat });
  const room = -20 * Math.log10(Math.max(sound.peak, 1e-3));
  const auto = pads.level && sound.lufs != null ? Math.min(-18 - sound.lufs, room) : 0;
  const loud = Math.min(1, 10 ** ((auto + sound.volume) / 20)) * Math.max(0.1, pads.me / 100);
  const gain = context.createGain();
  const [from, length] = [context.currentTime + 0.02, buffer.duration];
  gain.gain.setValueAtTime(sound.fade_in ? 0 : loud, from);
  if (sound.fade_in) gain.gain.linearRampToValueAtTime(loud, from + sound.fade_in);
  if (sound.fade_out && !sound.repeat) {
    gain.gain.setValueAtTime(loud, Math.max(from + sound.fade_in, from + length - sound.fade_out));
    gain.gain.linearRampToValueAtTime(0, from + length);
  }
  node.connect(gain).connect(context.destination);
  node.onended = stopLocal;
  node.start(from);
  local = { id: sound.id, node, context, from, length, done };
  const follow = () => {
    if (local?.node !== node) return;
    paintPlaying();
    requestAnimationFrame(follow);
  };
  follow();
}

const localProgress = () => Math.min(1, Math.max(0, ((local.context.currentTime - local.from) / local.length) % 1));

async function playSound(sound) {
  try {
    if (running) {
      stopLocal();
      await invoke("pads_play", { id: sound.id });
      if (pads.audience !== "others" && phonesOpen === null) note("Os outros ouvem. Para ouvir também, escolha Seu fone na tela Voz.");
      return;
    }
    if (local?.id === sound.id) return stopLocal();
    await playLocal(sound);
    note("Só você ouviu. Clique em Ligar para os outros ouvirem.");
  } catch (e) {
    note(String(e), true);
  }
}

let playingNow = [];
let pausedNow = false;
let shown = "";
function paintPlaying(force = false) {
  const now = new Map(playingNow);
  if (local) now.set(local.id, localProgress());
  const text = [...now.keys()].join() + pausedNow;
  if (force || text !== shown) {
    shown = text;
    for (const [id, box] of cards) box.classList.toggle("playing", now.has(id));
    $("pad-stop").disabled = $("pad-pause").disabled = now.size === 0;
    $("pad-pause").disabled ||= Boolean(local);
    $("pad-pause").setAttribute("aria-pressed", pausedNow);
    $("pad-pause").textContent = pausedNow ? "Continuar" : "Pausar";
    document.body.classList.toggle("sounding", now.size > 0);
  }
  for (const [id, progress] of now) cards.get(id)?.style.setProperty("--played", `${progress * 100}%`);
}

$("pad-stop").addEventListener("click", () => {
  stopLocal();
  invoke("pads_stop", { id: null });
});
$("pad-pause").addEventListener("click", () => invoke("pads_pause", { on: !pausedNow }));

/* ---------- recording ---------- */

let recordTimer = 0;
function recorder(state) {
  clearInterval(recordTimer);
  $("pad-recorder").hidden = state === "closed";
  $("pad-recorder").classList.toggle("live", state === "live");
  $("pad-record-choose").hidden = state !== "choose";
  $("pad-record-run").hidden = state !== "live";
  $("pad-record").disabled = state !== "closed";
  $("pad-record-text").textContent = "O que você quer gravar?";
}

async function finishRecording(keep) {
  recorder("closed");
  try {
    const sound = await invoke("pads_record_end", { keep });
    if (!sound) return;
    added({ added: [sound], failed: [] });
    openEditor(sound.id);
  } catch (e) {
    note(String(e), true);
  }
}

$("pad-record").addEventListener("click", () => recorder("choose"));
$("pad-record-cancel").addEventListener("click", () => recorder("closed"));
$("pad-record-keep").addEventListener("click", () => finishRecording(true));
$("pad-record-drop").addEventListener("click", () => finishRecording(false));
$("pad-record-choose").addEventListener("click", async (e) => {
  const source = e.target.dataset.source;
  if (!source) return;
  try {
    await invoke("pads_record", { source });
  } catch (err) {
    recorder("closed");
    return note(String(err), true);
  }
  recorder("live");
  const start = performance.now();
  const what = source === "voice" ? "sua voz" : "o som do PC";
  const show = () => {
    const passed = (performance.now() - start) / 1000;
    $("pad-record-text").textContent = `Gravando ${what}: ${Math.floor(passed)} s de 120`;
    if (passed >= 120) finishRecording(true);
  };
  show();
  recordTimer = setInterval(show, 500);
});

/* ---------- editor ---------- */

const editor = $("editor");
document.body.append(editor);
let editing = null;
let wave = [];
let saving = 0;

function drawWave() {
  const canvas = $("wave");
  const ratio = devicePixelRatio || 1;
  const [w, h] = [canvas.clientWidth, canvas.clientHeight];
  canvas.width = Math.round(w * ratio);
  canvas.height = Math.round(h * ratio);
  const g = canvas.getContext("2d");
  g.scale(ratio, ratio);
  const style = getComputedStyle(document.documentElement);
  const [on, off] = [style.getPropertyValue("--accent"), style.getPropertyValue("--groove")];
  const top = Math.max(24, ...wave);
  const count = Math.floor(w / 3);
  for (let i = 0; i < count; i++) {
    const from = Math.floor((i * wave.length) / count);
    const level = Math.max(0, ...wave.slice(from, Math.max(from + 1, Math.floor(((i + 1) * wave.length) / count))));
    const at = (i / count) * editing.duration;
    const inside = at >= editing.start && at <= editing.end;
    // The fades are seen as well as heard.
    let shape = 1;
    if (inside && editing.fade_in) shape = Math.min(shape, (at - editing.start) / editing.fade_in);
    if (inside && editing.fade_out) shape = Math.min(shape, (editing.end - at) / editing.fade_out);
    const size = Math.max(1, (level / top) * (h / 2 - 8) * shape);
    g.fillStyle = inside ? on : off;
    g.fillRect(i * 3, h / 2 - size, 2, size * 2);
  }
  g.fillStyle = style.getPropertyValue("--text");
  for (const t of [editing.start, editing.end]) g.fillRect(Math.min(w - 2, Math.max(0, (t / editing.duration) * w - 1)), 0, 2, h);
}

const editorSliders = {
  volume: signed,
  "fade-in": (v) => (v === 0 ? "Não" : seconds(v)),
  "fade-out": (v) => (v === 0 ? "Não" : seconds(v)),
};
const field = (id) => id.replace("-", "_");

function paintEditor() {
  const s = editing;
  for (const [id, show] of Object.entries(editorSliders)) {
    $(`pad-${id}`).value = s[field(id)];
    fillSlider($(`pad-${id}`), $(`pad-${id}-out`), show(Number(s[field(id)])));
  }
  $("cut-start").value = s.start;
  $("cut-end").value = s.end;
  $("cut-start-out").textContent = clock(s.start);
  $("cut-end-out").textContent = clock(s.end);
  $("cut-start").setAttribute("aria-valuetext", clock(s.start));
  $("cut-end").setAttribute("aria-valuetext", clock(s.end));
  $("cut-reset").hidden = s.start === 0 && s.end === s.duration;
  $("editor-length").textContent = clock(s.end - s.start);
  $("pad-key").textContent = s.hotkey ? keyLabel(s.hotkey) : "Escolher";
  $("pad-key-clear").hidden = !s.hotkey;
  drawWave();
}

async function openEditor(id) {
  editing = { ...sounds.find((s) => s.id === id) };
  wave = [];
  $("pad-name").value = editing.name;
  $("pad-category").value = editing.category;
  $("pad-repeat").checked = editing.repeat;
  $("pad-key-note").textContent = blocked.has(id) ? "Outro programa está usando este atalho. Escolha outro." : "Toca com qualquer programa na frente.";
  for (const side of ["start", "end"]) $(`cut-${side}`).max = editing.duration;
  removeAsk(false);
  editor.showModal();
  editor.querySelector(".ajustes-corpo").scrollTop = 0;
  $("pad-listen").focus();
  paintEditor();
  wave = await invoke("pads_wave", { id, slices: 600 });
  if (editing?.id === id) drawWave();
}

/** Saves what is on screen. Quick changes in a row become one write. */
function edit(values, wait = 300) {
  Object.assign(editing, values);
  paintEditor();
  clearTimeout(saving);
  saving = setTimeout(flush, wait);
}
async function flush() {
  if (!saving || !editing) return;
  clearTimeout(saving);
  saving = 0;
  const { id, name, category, start, end, fade_in, fade_out, volume, repeat } = editing;
  const current = sounds.find((s) => s.id === id);
  if (current) await change(current, { name, category, start, end, fade_in, fade_out, volume, repeat }).catch(() => {});
}

const least = 0.05;
$("cut-start").addEventListener("input", (e) => edit({ start: Math.max(0, Math.min(Number(e.target.value), editing.end - least)) }));
$("cut-end").addEventListener("input", (e) => edit({ end: Math.min(editing.duration, Math.max(Number(e.target.value), editing.start + least)) }));
$("cut-reset").addEventListener("click", () => edit({ start: 0, end: editing.duration }));
$("pad-name").addEventListener("input", (e) => edit({ name: e.target.value }));
$("pad-category").addEventListener("input", (e) => edit({ category: e.target.value }));
$("pad-repeat").addEventListener("change", (e) => edit({ repeat: e.target.checked }));
for (const id of Object.keys(editorSliders)) {
  $(`pad-${id}`).addEventListener("input", (e) => edit({ [field(id)]: Number(e.target.value) }));
}

let listening = false;
function listenKey(on) {
  listening = on;
  $("pad-key").classList.toggle("listening", on);
  if (on) $("pad-key").textContent = "Aperte as teclas";
  else paintEditor();
}
async function setKey(hotkey) {
  await flush();
  const current = sounds.find((s) => s.id === editing.id);
  try {
    const stored = await invoke("pads_update", { sound: { ...current, hotkey } });
    sounds = sounds.map((s) => (s.id === stored.id ? stored : s));
    blocked.delete(stored.id);
    editing.hotkey = stored.hotkey;
    $("pad-key-note").textContent = hotkey ? "Pronto. Toca com qualquer programa na frente." : "Sem atalho.";
    paintList();
  } catch (e) {
    $("pad-key-note").textContent = String(e);
  }
  listenKey(false);
}
$("pad-key").addEventListener("click", () => listenKey(!listening));
$("pad-key").addEventListener("blur", () => listening && listenKey(false));
$("pad-key").addEventListener("keydown", (e) => {
  if (!listening) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.key === "Escape") return listenKey(false);
  const key = keyFrom(e);
  if (key) setKey(key);
});
$("pad-key-clear").addEventListener("click", () => setKey(null));

$("pad-listen").addEventListener("click", async () => {
  if (local) return stopLocal();
  await flush();
  $("pad-listen").textContent = "Parar";
  try {
    await playLocal(sounds.find((s) => s.id === editing.id), () => ($("pad-listen").textContent = "Ouvir"));
  } catch (e) {
    $("pad-listen").textContent = "Ouvir";
    $("pad-key-note").textContent = String(e);
  }
});

let removeTimer = 0;
function removeAsk(on) {
  clearTimeout(removeTimer);
  $("pad-remove").classList.toggle("perigo", on);
  $("pad-remove").textContent = on ? "Excluir de vez" : "Excluir";
  if (on) removeTimer = setTimeout(() => removeAsk(false), 5000);
}
$("pad-remove").addEventListener("click", async () => {
  if (!$("pad-remove").classList.contains("perigo")) return removeAsk(true);
  const { id, name } = editing;
  clearTimeout(saving);
  editing = null;
  editor.close();
  try {
    await invoke("pads_remove", { id });
    sounds = sounds.filter((s) => s.id !== id);
    paintList();
    note(`${name} saiu do Vozen. O arquivo original continua onde estava.`);
  } catch (e) {
    note(String(e), true);
  }
});
$("pad-done").addEventListener("click", () => editor.close());
editor.addEventListener("click", (e) => e.target === editor && editor.close());
editor.addEventListener("close", async () => {
  stopLocal();
  listening = false;
  await flush();
  editing = null;
});
addEventListener("resize", () => editing && drawWave());

/* ---------- from the app ---------- */

Object.assign(window.vozen, {
  playing(list, paused) {
    playingNow = list;
    pausedNow = paused;
    paintPlaying();
  },
  dragging(on) {
    if (on) view("pads");
    document.body.classList.toggle("dropping", on);
  },
  imported: added,
});
addEventListener("keydown", (e) => {
  if (e.ctrlKey && e.key === "f" && !document.querySelector("dialog[open]")) {
    e.preventDefault();
    view("pads");
    $("pad-search").focus();
    $("pad-search").select();
  }
});

paintOptions();
sendOptions();
view(["pads", "takes"].includes(saved.view) ? saved.view : "voice");
loadSounds().catch((e) => note(String(e), true));
