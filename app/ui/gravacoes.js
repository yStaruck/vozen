"use strict";

// Aba Gravação: o botão grande, o tempo e a lista. Quem grava é o motor de som, então trocar de
// aba não interrompe nem a voz, nem os sons, nem a gravação.

let takes = [];
let tapeTimer = 0;

function tapeNote(text, bad = false) {
  clearTimeout(tapeTimer);
  $("tape-note").textContent = text;
  $("tape-note").hidden = !text;
  $("tape-note").classList.toggle("warn", bad);
  if (text) tapeTimer = setTimeout(() => tapeNote(""), bad ? 9000 : 5000);
}

const clockOf = (s) => {
  const two = (n) => String(n).padStart(2, "0");
  const [h, m] = [Math.floor(s / 3600), Math.floor(s / 60) % 60];
  return `${h ? `${h}:${two(m)}` : m}:${two(Math.floor(s) % 60)}`;
};
const dayOf = (ms) =>
  new Date(ms).toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" });

/** Chamado pelo app.js a cada meio segundo e em toda mudança. */
function paintTape(live, seconds = 0) {
  document.body.classList.toggle("taping", live);
  $("tape-time").textContent = clockOf(seconds);
  $("tape").setAttribute("aria-pressed", live);
  $("tape-label").textContent = live ? "Parar e guardar" : "Gravar";
  $("tape").disabled = !live && !running;
  $("tape-state").textContent = live
    ? "Gravando sua voz e os sons"
    : running
      ? "Pronto para gravar"
      : "Ligue o Vozen para gravar";
}

function tapeButton(text, label, run) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "btn";
  b.textContent = text;
  b.setAttribute("aria-label", `${text} ${label}`);
  b.addEventListener("click", run);
  return b;
}

async function tapeRun(command, args, done) {
  try {
    await invoke(command, args);
    if (done) tapeNote(done);
  } catch (e) {
    tapeNote(String(e), true);
  }
  await loadTakes();
}

function tapeRename(row, take) {
  const field = document.createElement("input");
  field.className = "text";
  field.value = take.name;
  field.maxLength = 80;
  field.setAttribute("aria-label", "Nome da gravação");
  let over = false;
  const end = (save) => {
    if (over) return;
    over = true;
    const to = field.value.trim();
    if (save && to && to !== take.name) tapeRun("session_rename", { from: take.name, to });
    else paintTakes();
  };
  field.addEventListener("keydown", (e) => {
    if (e.key === "Enter") end(true);
    if (e.key === "Escape") end(false);
  });
  field.addEventListener("blur", () => end(true));
  row.querySelector(".tape-name").replaceChildren(field);
  field.focus();
  field.select();
}

function paintTakes() {
  const rows = takes.map((take) => {
    const row = document.createElement("li");
    const name = document.createElement("div");
    name.className = "tape-name";
    const title = document.createElement("strong");
    title.textContent = take.name;
    const when = document.createElement("small");
    when.textContent = dayOf(take.when);
    name.append(title, when);
    const length = document.createElement("span");
    length.className = "tape-length";
    length.textContent = clockOf(take.seconds);
    row.append(
      name,
      length,
      tapeButton("Ouvir", take.name, () => tapeRun("session_play", { name: take.name })),
      tapeButton("Renomear", take.name, () => tapeRename(row, take)),
      tapeButton("Apagar", take.name, () => tapeRun("session_remove", { name: take.name }, `“${take.name}” foi para a Lixeira.`)),
    );
    return row;
  });
  $("tape-list").replaceChildren(...rows);
  $("tape-empty").hidden = takes.length > 0;
}

async function loadTakes() {
  try {
    const all = await invoke("session_list");
    // a que está sendo gravada agora entra na lista quando terminar
    takes = (all ?? []).filter((t) => t.name !== takeName);
  } catch (e) {
    takes = [];
    tapeNote(String(e), true);
  }
  paintTakes();
}

$("tape").addEventListener("click", () => $("take").click());
$("tape-folder").addEventListener("click", () => invoke("session_folder").catch((e) => tapeNote(String(e), true)));
paintTape(false);
