# vozen · 15/12/2026

1. **Objetivo** — Tarefas 12–14, M1.06 a M1.08.
2. **Ambiente** — Windows, Cargo 1.100.1, Node 26.13.0.
3. **Git** — C:/Users/staru/Documents/GitHub/vozen, github.com/yStaruck/vozen, worktree principal. Branch codex/m1-no-alloc. Histórico anterior 611bab0 feat(core): compose gain and limiter (M1.07) / 6f0cd93 feat(core): add peak limiter with exponential release (M1.06) / 804a1d6 Merge pull request #10 from yStaruck/codex/rename-vozen / d26e45b Merge pull request #9 from yStaruck/claude/brand / 3e1d191 docs: atualiza guias e referências do Vozen / dec8a39 refactor: renomeia pacotes e executável do Vozen / dae5b2a docs(marca): BRAND.md e logos SVG / ba3ab33 Merge pull request #8 from yStaruck/chore/publico / f4f44e3 chore: all-rights-reserved license and polished README / 2a48b70 Merge pull request #7 from yStaruck/feat/meter-bus. Alterações desta tarefa incluídas no PR.
4. **Serviços** — GitHub Actions.
5. **Estado** — Limitador mono testado com sinais sintéticos. Sem microfone ou integração de áudio.
6. **Decisão** — Ataque instantâneo e recuperação exponencial, teto máximo de segurança de -0,1 dBFS.
7. **Arquivos** — crates/core/src/limiter.rs, chain.rs, tests/no_alloc.rs, lib.rs e docs/PROXIMOS-PASSOS.md.
8. **Ambiente local** — nenhuma variável nova exigida.
9. **Verificação** — cargo fmt --all --check, cargo clippy --workspace --all-targets --locked -- -D warnings, cargo test --workspace --locked, cargo build --workspace --locked e cargo build --release --locked --bin vozen.
10. **Bugs** — nenhum erro local pendente identificado. Integração entre PRs a confirmar.
11. **Responsáveis** — Germano autoriza revisão e integração. Codex resolve conflitos e retesta. Claude Code sem atribuições.
12. **Sequência** — Integrar #11, #12 e este PR nessa ordem, redirecionando a base para main após cada merge. Depois listar dispositivos.
13. **Atenção** — PRs independentes sobre main. Conferir alterações concorrentes antes de integrar.
