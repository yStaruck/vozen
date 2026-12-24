/*
 * familia.js: abertura e configurações comuns do Vozen e do Cam-men.
 * O arquivo é igual nos dois. O que é de um app só entra por familia.iniciar().
 */
"use strict";
window.familia = (() => {
  const invoke = window.__TAURI__?.core.invoke;
  const CHAVE = "familia.prefs";
  const PADRAO = { abertura: "windows", zoom: "1", naFrente: false, ligarAoAbrir: false };
  let prefs = { ...PADRAO };
  try {
    prefs = { ...prefs, ...JSON.parse(localStorage.getItem(CHAVE)) };
  } catch {
    // ajuste estragado: vale o padrão
  }

  const guardar = (chave, valor) => {
    prefs[chave] = valor;
    localStorage.setItem(CHAVE, JSON.stringify(prefs));
  };

  /** Tamanho da interface e janela na frente. Devolve a versão do app. */
  const aplicarJanela = () => invoke?.("window_prefs", { zoom: Number(prefs.zoom) || 1, onTop: Boolean(prefs.naFrente) });

  const criar = (tag, props = {}, ...filhos) => {
    const no = Object.assign(document.createElement(tag), props);
    no.append(...filhos);
    return no;
  };

  /* ---------- abertura: as peças da mira se fecham sobre o ponto e viram a marca ---------- */

  const calma = matchMedia("(prefers-reduced-motion: reduce)");
  const mola = "cubic-bezier(0.3, 1.35, 0.5, 1)";
  const freia = "cubic-bezier(0.22, 1, 0.36, 1)";

  async function abrir(tela) {
    const marca = tela.querySelector("svg");
    const nome = tela.querySelector(".abertura-nome");
    const video = tela.dataset.estilo === "mira";
    const anima = (no, quadros, duration, delay = 0, easing = freia) => no.animate(quadros, { duration, delay, easing, fill: "both" });
    const letras = [...nome.textContent].map((letra) => criar("span", { textContent: letra }));
    nome.replaceChildren(...letras);

    // o começo é a marca sozinha no centro; depois ela dá lugar ao nome
    const desvio = (nome.offsetWidth + parseFloat(getComputedStyle(tela.firstElementChild).columnGap)) / 2;
    tela.classList.add("pronta");
    [...marca.querySelectorAll(".peca")].forEach((peca, i) => {
      const [x, y] = [[-1, -1], [1, -1], [1, 1], [-1, 1]][i];
      anima(peca, [
        { transform: `translate(${x * 9}px, ${y * 9}px) rotate(${video ? 90 : -120}deg) scale(1.5)`, opacity: 0 },
        { opacity: 1, offset: 0.4 },
        { transform: "none", opacity: 1 },
      ], 560, i * 28, mola);
    });
    anima(marca.querySelector(".ponto"), [{ transform: "scale(0)" }, { transform: "none" }], 380, 90, mola);
    anima(marca.querySelector(".anel"), [{ transform: "scale(0.4)", opacity: 0 }, { transform: "none", opacity: 1 }], 380, 330);
    // Vozen: uma onda sai do ponto. Cam-men: a mira trava, como foco de câmera.
    if (video) anima(marca.querySelector(".mira"), [{ transform: "none" }, { transform: "scale(0.9)" }, { transform: "none" }], 260, 560);
    else anima(marca.querySelector(".onda"), [{ transform: "scale(0.9)", opacity: 0 }, { opacity: 0.8, offset: 0.15 }, { transform: "scale(2.6)", opacity: 0 }], 620, 480);
    anima(marca, [{ transform: `translateX(${desvio}px)` }, { transform: "none" }], 460, 640);
    letras.forEach((letra, i) =>
      anima(letra, [{ transform: video ? "translateX(-14px)" : "scaleY(0.1)", opacity: 0 }, { transform: "none", opacity: 1 }], 340, 700 + i * 34));

    await new Promise((pronto) => {
      const tempo = setTimeout(pronto, 1420);
      for (const tipo of ["pointerdown", "keydown"]) addEventListener(tipo, () => { clearTimeout(tempo); pronto(); }, { once: true });
    });

    // a marca pousa no lugar dela, no alto da janela
    const alvo = document.querySelector(".brand-mark").getBoundingClientRect();
    const de = marca.getBoundingClientRect();
    anima(marca, [{ transform: "none" }, { transform: `translate(${alvo.left - de.left}px, ${alvo.top - de.top}px) scale(${alvo.width / de.width})` }], 360);
    anima(nome, [{ opacity: 1 }, { opacity: 0 }], 140);
    await anima(tela, [{ backgroundColor: getComputedStyle(tela).backgroundColor }, { backgroundColor: "transparent" }], 360).finished;
  }

  /** Sem deslocamento: a marca pronta aparece e some. */
  async function abrirSuave(tela) {
    tela.classList.add("pronta");
    const conteudo = tela.firstElementChild;
    await conteudo.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, fill: "both" }).finished;
    await tela.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 260, delay: 420, fill: "both" }).finished;
  }

  const molde = document.getElementById("abertura");
  async function abertura() {
    document.getElementById("abertura")?.remove();
    const modo = prefs.abertura === "windows" ? (calma.matches ? "suave" : "completa") : prefs.abertura;
    if (!molde || modo === "nao") return;
    const tela = molde.cloneNode(true);
    document.body.append(tela);
    try {
      await (modo === "suave" ? abrirSuave : abrir)(tela);
    } finally {
      tela.remove();
    }
  }

  /* ---------- configurações ---------- */

  function linha(item) {
    if (item.tipo === "botao") {
      const botao = criar("button", { type: "button", className: "btn", textContent: item.nome });
      let volta = 0;
      botao.addEventListener("click", () => {
        if (item.confirmar && !volta) {
          botao.textContent = item.confirmar;
          botao.classList.add("perigo");
          volta = setTimeout(() => { volta = 0; botao.textContent = item.nome; botao.classList.remove("perigo"); }, 5000);
          return;
        }
        clearTimeout(volta);
        volta = 0;
        item.ao();
      });
      return criar("div", { className: "field" }, botao, criar("p", { className: "hint", textContent: item.dica ?? "" }));
    }
    const id = `cfg-${item.chave}`;
    const mudou = (valor) => { guardar(item.chave, valor); item.ao?.(valor); };
    if (item.tipo === "chave") {
      const caixa = criar("input", { id, type: "checkbox", checked: Boolean(prefs[item.chave] ?? item.padrao) });
      caixa.setAttribute("role", "switch");
      caixa.addEventListener("change", () => mudou(caixa.checked));
      return criar("label", { className: "switch" }, caixa, criar("span", { className: "track" }),
        criar("span", {}, item.nome, criar("small", { textContent: item.dica ?? "" })));
    }
    const lista = criar("select", { id });
    const preencher = (opcoes) => {
      lista.replaceChildren(...opcoes.map(([valor, texto]) => new Option(texto, valor)));
      lista.value = prefs[item.chave] ?? opcoes[0][0];
      if (lista.selectedIndex < 0) lista.selectedIndex = 0;
    };
    preencher(typeof item.opcoes === "function" ? [["", "Padrão do Windows"]] : item.opcoes);
    if (typeof item.opcoes === "function") item.atualizar = async () => preencher(await item.opcoes());
    lista.addEventListener("change", () => mudou(lista.value));
    return criar("div", { className: "field" }, criar("label", { htmlFor: id, textContent: item.nome }), lista,
      ...(item.dica ? [criar("p", { className: "hint", textContent: item.dica })] : []));
  }

  function iniciar({ nome, padrao = {}, grupos, restaurar }) {
    prefs = { ...padrao, ...prefs };
    const comuns = {
      titulo: "Aparência",
      itens: [
        { tipo: "lista", chave: "zoom", nome: "Tamanho da interface", ao: aplicarJanela, opcoes: [["0.9", "Compacto"], ["1", "Normal"], ["1.15", "Grande"], ["1.3", "Muito grande"]] },
        { tipo: "chave", chave: "naFrente", nome: "Manter a janela na frente", dica: "Fica por cima dos outros programas", ao: aplicarJanela },
        { tipo: "lista", chave: "abertura", nome: "Animação de abertura", dica: "Dura menos de 2 segundos e um clique pula. Escolha para ver.", ao: () => { document.querySelector(".ajustes").close(); abertura(); },
          opcoes: [["windows", "Seguir o Windows"], ["completa", "Completa"], ["suave", "Suave, sem movimento"], ["nao", "Desligada"]] },
      ],
    };
    const sobre = {
      titulo: "Sobre",
      itens: [{ tipo: "botao", nome: "Voltar tudo ao padrão", confirmar: "Clique de novo para confirmar", dica: restaurar.dica,
        ao: async () => { await restaurar.ao(); localStorage.clear(); location.reload(); } }],
    };
    const todos = [...grupos, comuns, sobre];
    const versao = criar("span", { className: "hint", textContent: nome });
    const fechar = criar("button", { type: "button", className: "btn primary", textContent: "Pronto" });
    const caixa = criar("dialog", { className: "ajustes" },
      criar("header", {}, criar("h2", { id: "ajustes-titulo", textContent: "Configurações" }), versao),
      criar("div", { className: "ajustes-corpo" }, ...todos.map((grupo) =>
        criar("section", {}, criar("h3", { textContent: grupo.titulo }), ...grupo.itens.map(linha)))),
      criar("footer", {}, fechar));
    caixa.setAttribute("aria-labelledby", "ajustes-titulo");
    document.body.append(caixa);
    fechar.addEventListener("click", () => caixa.close());
    caixa.addEventListener("click", (e) => e.target === caixa && caixa.close());

    const mostrar = () => {
      if (caixa.open) return;
      caixa.showModal();
      fechar.focus();
      for (const grupo of todos) for (const item of grupo.itens) item.atualizar?.().catch(() => {});
    };
    document.getElementById("ajustes").addEventListener("click", mostrar);
    addEventListener("keydown", (e) => {
      if (e.ctrlKey && e.key === ",") { e.preventDefault(); mostrar(); }
    });
    aplicarJanela()?.then((v) => (versao.textContent = `${nome} ${v}`)).catch(() => {});
  }

  abertura();
  return { iniciar, prefs: () => prefs };
})();
