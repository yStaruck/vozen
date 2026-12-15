<div align="center">

# 🎙️ Vozen

**Seu microfone com som de estúdio, em tempo real.**

<sub>Rust · DSP · WASAPI · Tauri · parte do [grimório do staruck](https://github.com/yStaruck)</sub>

[![CI](https://github.com/yStaruck/vozen/actions/workflows/ci.yml/badge.svg)](https://github.com/yStaruck/vozen/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-stable-b7410e?style=flat-square&logo=rust&logoColor=white&labelColor=1a1030) ![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square&logo=windows&logoColor=white&labelColor=1a1030) ![Status](https://img.shields.io/badge/status-na%20forja%20(M1)-f5c46b?style=flat-square&labelColor=1a1030) ![Licença](https://img.shields.io/badge/licen%C3%A7a-todos%20os%20direitos%20reservados-8b5cf6?style=flat-square&labelColor=1a1030)

</div>

[![CI](https://github.com/yStaruck/vozen/actions/workflows/ci.yml/badge.svg)](https://github.com/yStaruck/vozen/actions/workflows/ci.yml)

Fundação de um **aplicativo para Windows que ajusta a entrada de áudio (microfone)** em tempo real, com baixa latência e baixo consumo.

> Status: em desenvolvimento (M1). O plano completo está em [docs/PLANO-V1.md](docs/PLANO-V1.md) e a fila diária em [docs/PROXIMOS-PASSOS.md](docs/PROXIMOS-PASSOS.md).

## Recursos planejados

- **Ganho** de entrada
- **Noise gate** (corta ruído de fundo quando você não fala)
- **Supressão de ruído** com RNNoise (`nnnoiseless`)
- **Equalizador** paramétrico
- **Compressor** (e limitador de segurança)
- **Presets** em JSON (`voz-clara`, `podcast`, `jogo-noturno`)
- **Medidor em tempo real** (pico/RMS)
- **Estúdio**: ouvir a própria voz (monitor) enquanto ajusta
- **Modificador de voz** (tom, robô, rádio)
- **Soundpad**: tocar MP3/WAV na entrada do microfone com atalho
- **Baixa latência** com WASAPI em modo compartilhado (meta de 30 a 45 ms ponta a ponta)

## Como funciona (resumo)

```
Microfone -> WASAPI (cpal) -> Ganho -> RNNoise -> Gate -> EQ -> Compressor -> Limitador -> Saída virtual
```

A saída precisa de um dispositivo de áudio virtual (por exemplo, VB-Cable) para que outros apps (Discord, OBS) usem o microfone tratado. Veja `docs/ARQUITETURA.md`.

## Documentação

| Documento | Conteúdo |
|-----------|----------|
| [docs/ARQUITETURA.md](docs/ARQUITETURA.md) | Pipeline de áudio (Mermaid), threads, latência |
| [docs/DSP.md](docs/DSP.md) | Cada etapa explicada de forma simples |
| [docs/STACK.md](docs/STACK.md) | Rust + cpal + nnnoiseless + Tauri |
| [ROADMAP.md](ROADMAP.md) | Marcos |
| [presets/](presets) | Presets de exemplo em JSON |
| [docs/PROXIMOS-PASSOS.md](docs/PROXIMOS-PASSOS.md) | Tarefas pequenas, uma por dia |

## Rodando

```bash
cargo run -p vozen-cli --bin vozen
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Licença

**Todos os direitos reservados.** O código está aberto para consulta e portfólio, mas não pode ser copiado, usado ou redistribuído sem autorização. Veja [LICENSE](LICENSE).

---

<div align="center"><sub>✦ feito por <a href="https://github.com/yStaruck">Germano Staruck</a> · o Mago do Código ✦</sub></div>
