// Recria as imagens do README a partir do app real, com uma voz sintética no cabo virtual.
// Uso: node docs/vitrine/capturar.mjs <voz.wav> <pasta com sons de exemplo> <toca.py>
// Precisa do app compilado, do VB-CABLE, do Chrome e do ffmpeg. Usa um perfil próprio, sem tocar no seu.
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, cpSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const [voice, sounds, player] = process.argv.slice(2);
const work = mkdtempSync(join(tmpdir(), "vozen-vitrine-"));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
mkdirSync(join(here, "telas"), { recursive: true });
cpSync(sounds, join(work, "sons"), { recursive: true });

async function connect(port) {
  let page;
  for (let i = 0; i < 60 && !page; i++) {
    try { page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page"); } catch {}
    if (!page) await wait(300);
  }
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  const open = new Map();
  let id = 0;
  ws.onmessage = (e) => { const m = JSON.parse(e.data); open.get(m.id)?.(m); };
  const send = (method, params = {}) => new Promise((r) => { open.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  return {
    send,
    async run(expression) {
      const { result } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? expression);
      return result.result.value;
    },
    async shot(file, clip) {
      const { result } = await send("Page.captureScreenshot", clip ? { clip, captureBeyondViewport: true } : {});
      writeFileSync(file, Buffer.from(result.data, "base64"));
    },
  };
}

const app = spawn(join(root, "app/src-tauri/target/release/vozen-app.exe"), {
  env: { ...process.env, VOZEN_DIR: join(work, "sons"), WEBVIEW2_USER_DATA_FOLDER: join(work, "perfil"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9431" },
});
const speaker = spawn("python", [player, voice, "CABLE Input", "40"]);
let chrome;
try {
  const ui = await connect(9431);
  await wait(1500);
  await ui.send("Emulation.setDeviceMetricsOverride", { width: 1200, height: 780, deviceScaleFactor: 2, mobile: false });
  console.log("microfones na lista:", await ui.run("[...$('input').options].map(o=>o.textContent).join(' | ')"));
  console.log("já escolhidos:", await ui.run("['input','output','phones'].map(i=>chosen(i)?.name).join(' | ')+' / '+$('phones-hint').textContent"));
  // A tela esconde a ponta do cabo; a demonstração a usa no lugar de um microfone de verdade,
  // e envia para uma saída muda: entrar e sair pelo mesmo cabo daria eco.
  await ui.run(`(async()=>{const l=await invoke('list_devices');const i=l.inputs.findIndex(isCableEnd);
    $('input').append(new Option(l.inputs[i],i));$('input').value=i;$('output').value=l.outputs.findIndex(n=>/Steam Streaming Speakers/.test(n));
    $('phones').value=l.outputs.findIndex(wears);$('phones').dispatchEvent(new Event('change'));$('power').click()})()`);
  await wait(6000);
  console.log("ligado:", await ui.run("[$('state').textContent,$('detail').textContent,$('monitor').checked,$('phones-hint').textContent].join(' | ')"));
  await ui.run(`$('input').selectedOptions[0].textContent='Microfone (USB)';$('phones').selectedOptions[0].textContent='Fones de ouvido (USB)';
    $('output').selectedOptions[0].textContent='CABLE Input (VB-Audio Virtual Cable)';$('hint').textContent='No Discord, no jogo ou na reunião, escolha CABLE Output como microfone.'`);
  await ui.shot(join(here, "telas/voz.png"));
  await ui.run("document.querySelector('[data-id=monstro]').click()");
  await wait(3500);
  await ui.shot(join(here, "telas/efeitos.png"));
  const by = (n) => `sounds.find(s=>s.name==='${n}')`;
  for (const [n, k] of [["Vitória", 7], ["Ba dum tss", 8], ["Buzina", 9]]) await ui.run(`change(${by(n)},{hotkey:'Ctrl+Alt+Digit${k}'})`);
  await ui.run("view('pads')");
  await ui.run(`playSound(${by("Vitória")})`);
  await wait(650);
  await ui.shot(join(here, "telas/sons.png"));
  await ui.run("$('power').click()");

  chrome = spawn("C:/Program Files/Google/Chrome/Application/chrome.exe", ["--headless=new", "--remote-debugging-port=9432",
    `--user-data-dir=${join(work, "chrome")}`, "--allow-file-access-from-files", pathToFileURL(join(here, "arte.html")).href]);
  const page = await connect(9432);
  await page.send("Emulation.setDeviceMetricsOverride", { width: 1200, height: 900, deviceScaleFactor: 2, mobile: false });
  await page.send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  await page.run("document.fonts.ready.then(()=>1)");
  await wait(800);
  for (const id of ["topo", "sons", "efeitos", "caminho"]) {
    const clip = await page.run(`(()=>{const r=document.getElementById('${id}').getBoundingClientRect();return{x:r.x+scrollX,y:r.y+scrollY,width:r.width,height:r.height,scale:1}})()`);
    const png = join(work, `${id}.png`);
    await page.shot(png, clip);
    spawnSync("ffmpeg", ["-y", "-i", png, "-c:v", "libwebp", "-quality", "88", join(root, "docs/img", `${id}.webp`)]);
  }
} finally {
  for (const p of [app, speaker, chrome]) p?.kill();
  await wait(1500);
  try { rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 }); } catch {}
}
process.exit(0);
