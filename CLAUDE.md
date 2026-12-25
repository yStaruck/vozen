# Vozen — guia para sessões do Claude Code

App **desktop para Windows** (não é SaaS) em Rust que trata o microfone em tempo real:
volume sem estalos, supressão de ruído (RNNoise), "Estúdio" com monitor/EQ/compressor,
soundpad com atalhos globais e modificador de voz. Saída para outros apps via VB-Cable.

## Onde está tudo
- Plano completo (marcos M0–M6, threads, latência, presets v2, CI, licenças): `docs/PLANO-V1.md`
- Fila de tarefas diárias (uma por commit): `docs/PROXIMOS-PASSOS.md`
- Arquitetura e DSP explicados: `docs/ARQUITETURA.md`, `docs/DSP.md`, `docs/STACK.md`
- Código atual: workspace com `crates/core` (DSP puro: `dsp.rs` com ganho, GainSmoother, clamp; `gate.rs`; `denoise.rs`; `pipeline.rs`; `resample.rs`; `biquad.rs` com passa-altas; `meter.rs`; `testsig.rs` com sinais de teste e Goertzel; `params.rs` com `AtomicF32` e `EngineParams`; `meter_bus.rs` com o medidor sem trava `MeterBus`) e `crates/cli` (`main.rs`)
- Presets de exemplo: `presets/*.json`

## Estado (10/12/2026; o atual está no handoff mais recente em `docs/handoff/`)
- `main` com M0 concluído e M1 em andamento: tarefas 1–11 feitas (workspace, CI Windows + Linux, `testsig`, `params`, `meter_bus`). 28 testes passando.
- Fluxo: uma branch e um PR por tarefa, mesclado com *merge commit* (nunca squash) depois do CI verde.
- Próxima: **tarefa 12** (Limitador, M1.06). Veja `docs/PROXIMOS-PASSOS.md`.

## Regras
- O dono não é desenvolvedor experiente: responder em PT-BR, curto e simples.
- Uma tarefa por vez, citando o ID do plano (ex.: "M1.06"); cada commit passa em
  `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`.
- Commits em inglês (Conventional Commits); corpo do PR em PT-BR.
- Código de tempo real: sem alocação, sem lock, sem `unwrap()` no callback de áudio.
- VB-Cable: só o pacote oficial intacto, dentro do instalador, com o crédito e o aviso de donationware
  que a VB-Audio pede (decisão do dono, 25/12/2026). Nunca no Git; nunca o A+B ou o C+D. Não copiar código GPL.
