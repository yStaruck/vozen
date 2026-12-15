# vozen · 15/12/2026

1. **Objetivo** — Tarefas 12–25, M1.06 a M1.19, PRs #11–24.
2. **Ambiente** — Windows, Cargo 1.100.1, Node 26.13.0.
3. **Git** — C:/Users/staru/Documents/GitHub/vozen, github.com/yStaruck/vozen, worktree principal. Branch codex/m1-guia-windows. Histórico anterior 696e7df feat(engine): report unsupported audio sample rates (M1.18) / cedb87a feat(cli): render WAV through the voice chain (M1.17) / 011722b feat(cli): control gain and bypass from stdin (M1.16) / 65586d7 feat(cli): monitor input and processed peaks at 20 Hz (M1.15) / a0c3844 feat(engine): process gain and limiter in the callback (M1.14) / e472fdd feat(engine): stream raw duplex audio on Windows (M1.13) / 58c2569 feat(engine): compensate clock drift in the audio ring (M1.12) / 64e69d8 feat(engine): convert interleaved and mono audio (M1.11) / cdf17db feat(engine): detect the VB-Cable playback endpoint (M1.10) / 07d839f feat(engine): list Windows audio devices (M1.09). Alterações desta tarefa incluídas no PR.
4. **Serviços** — GitHub Actions.
5. **Estado** — 45 testes locais, incluindo DSP, deriva, callbacks falsos, comandos e WAV em memória. CPAL compilado, sem dispositivo real.
6. **Decisão** — Ataque instantâneo e recuperação exponencial, teto máximo de segurança de -0,1 dBFS.
7. **Arquivos** — crates/core, crates/engine, crates/cli, Cargo, docs/PROXIMOS-PASSOS.md e docs/CONFIGURACAO-WINDOWS.md.
8. **Ambiente local** — nenhuma variável nova exigida.
9. **Verificação** — cargo fmt --all --check, cargo clippy --workspace --all-targets --locked -- -D warnings, cargo test --workspace --locked, cargo build --workspace --locked e cargo build --release --locked --bin vozen.
10. **Bugs** — nenhum erro local pendente identificado. Integração entre PRs a confirmar.
11. **Responsáveis** — Germano autoriza revisão e integração. Codex resolve conflitos e retesta. Claude Code sem atribuições.
12. **Sequência** — Revisar e integrar #11–24 em ordem. Redirecionar cada base para main após o anterior. Germano valida dispositivos e latência na tarefa 26. Sem tag nesta rodada.
13. **Atenção** — PRs em sequência a partir do #11. O contador inclui o enchimento inicial. Conferir alterações concorrentes antes de integrar.
