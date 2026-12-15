# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e [SemVer](https://semver.org/lang/pt-BR/).

## [Não lançado]

### Alterado
- Renomeado para Vozen. O executável agora se chama `vozen`.

### Adicionado
- M2.01 · Framer isolado com atraso de 480 amostras. Testado com blocos sintéticos. Ainda sem RNNoise ou integração ao callback.
- Documentação de arquitetura (pipeline em Mermaid), DSP e stack.
- Presets de exemplo: `voz-clara`, `podcast`, `jogo-noturno`.
- Esqueleto Rust com ganho, noise gate e medidor de pico/RMS, com testes.
- CI com `cargo fmt --check`, `cargo check`, `cargo test` e validação dos presets.
- `GainSmoother`: rampa de ganho de ~10 ms, sem estalos ao mudar o volume.
- `clamp_gain_db`: limita o ganho entre -20 e +40 dB.
- Filtro passa-altas (`Biquad::high_pass`) para cortar ronco e zumbido grave.
