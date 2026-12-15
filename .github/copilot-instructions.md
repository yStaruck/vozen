# Instruções para o GitHub Copilot

Projeto: **Vozen**
Stack: Rust, cpal (WASAPI), nnnoiseless (RNNoise), Tauri para a UI no futuro, Windows

## Regras gerais

- Responda sempre em **português do Brasil (pt-BR)**.
- Comentários no código podem ser em inglês; documentação e mensagens para o usuário em pt-BR.
- Prefira **mudanças pequenas e focadas**: uma ideia por commit/PR.
- Mantenha tudo **leve**: evite dependências novas sem justificar. Se precisar de uma, explique o custo (tamanho, RAM, tempo de build).
- Não adicione frameworks, bundlers ou abstrações que o projeto ainda não precisa.
- Explique brevemente o "porquê" antes de mudanças grandes.
- Use Conventional Commits em inglês (`feat:`, `fix:`, `docs:`, `chore:`, `ci:`, `refactor:`, `test:`).
- Atualize o `CHANGELOG.md` quando a mudança for visível para quem usa o projeto.

## Específico do projeto


- O **callback de áudio é tempo real**: sem alocação, sem locks (`Mutex`), sem I/O, sem `println!`, sem `unwrap()`.
- Comunicação UI <-> áudio por atômicos (`AtomicU32` com `f32::to_bits`) ou ring buffers sem lock.
- Níveis sempre em dB/dBFS; converta com `db_to_linear` e `linear_to_db` de `crates/core/src/dsp.rs`.
- Suavize mudanças de parâmetros (rampas) para evitar cliques.
- Cada etapa de DSP nova vem com testes unitários usando sinais sintéticos (seno, silêncio, degrau).
- Evite dependências grandes; DSP simples deve ser escrito à mão.
- Antes de concluir, garanta que `cargo fmt --check`, `cargo clippy --workspace -- -D warnings` e `cargo test --workspace` passam.
- Consulte `docs/ARQUITETURA.md`, `docs/DSP.md` e o formato de `presets/README.md`.

