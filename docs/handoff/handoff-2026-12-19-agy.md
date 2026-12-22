# vozen · 19/12/2026 (Antigravity)

1. **Objetivo** — Assumir a liderança técnica do Vozen e entregar a integração do `Framer` (480 amostras / 10 ms) nos fluxos offline e ao vivo (`M2.01`), conforme `docs/specs/framer-stream.md`.
2. **Ambiente** — Windows, Rust estável (workspace `--locked`), Antigravity (dono técnico do Vozen por exceção explícita).
3. **Git** — `C:\Users\staru\Documents\GitHub\vozen`, `github.com/yStaruck/vozen`, branch `agy/m2-framer-stream` criada a partir de `main` (`5640ab2`). PRs externos preservados sem alteração: #25 (`codex/ci-audit`, aberto) e #32 (`claude/readme-estetica`, rascunho).
4. **Serviços** — GitHub CLI (`gh`) autenticado como `yStaruck`. Nenhuma dependência nova adicionada.
5. **Estado** — 55/55 testes locais passando (`vozen-cli`: 6, `vozen-core`: 33 + 1 `no_alloc`, `vozen-engine`: 13 + 1 `no_alloc` não silencioso + 1 `ring_limits`). Benchmark release offline (WAV 10 s 48 kHz mono PCM16, +6 dB): `37,10 ms` (`269,5x` tempo real, alvo `>50x`), saída exata de `960.044` bytes.
6. **Decisão** — Transformação identidade no `Framer` antes de `VoiceChain` (ganho + limitador) para manter o mesmo atraso de 480 amostras em bypass e desbloquear o `nnnoiseless` no `M2.02`. `README.md` mantido intacto para evitar conflito com o PR rascunho #32 (`claude/readme-estetica`).
7. **Arquivos** — `crates/cli/src/wav.rs`, `crates/engine/src/live.rs`, `docs/PROXIMOS-PASSOS.md`, `docs/handoff/handoff-2026-12-19-agy.md`.
8. **Ambiente local** — nenhuma variável nova exigida.
9. **Verificação** — `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (55/55) e `cargo build --release --locked --bin vozen`. Revisão: `engineering-reviewer` (`PASS WITH NOTES`, 0 defeitos confirmados). Quality gate: `excellence-judge` (`APPROVED WITH NON-BLOCKING OBSERVATIONS`, **95/100**).
10. **Bugs** — nenhum defeito bloqueante. Observação não bloqueante: adicionar casos `len = 0` e `len = 480` no teste de render offline.
11. **Responsáveis** — Antigravity lidera o Vozen; Germano aprova merge em `main`, decisão de visibilidade `PUBLIC` vs `LICENSE` de todos os direitos reservados e validação com hardware (`M1.20`).
12. **Sequência** — Revisar/mesclar o PR de `agy/m2-framer-stream`; próximo marco recomendado: `M2.02` (`nnnoiseless` dentro do `Framer`, mediante autorização da nova dependência).
13. **Atenção** — Latência real de hardware, CPU `< 2%` e RAM `< 30 MB` continuam pendentes do `M1.20`. Visibilidade `PUBLIC` com `LICENSE` restritivo reportada sem alteração.
