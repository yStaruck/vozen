# Próximos passos

Uma tarefa por dia, cada uma vira **um commit pequeno com teste**. O ID entre colchetes aponta para `docs/PLANO-V1.md`.
Antes de commitar: `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace`.

## Feitas

1. ✅ **Rampa de ganho**: `GainSmoother` (~10 ms), com teste.
2. ✅ **Limitar faixa do ganho**: `clamp_gain_db` (-20 a +40 dB), com testes.
4. ✅ **Biquad high-pass**: coeficientes RBJ, com testes.
5. ✅ **Plano salvo e PR #1 mesclada** [M0.1].
6. ✅ **Docs alinhados** [M0.2]: modo compartilhado, ordem RNNoise → Gate, latência realista, ROADMAP aponta para o plano.
7. ✅ **Workspace** [M1.01]: `crates/core` (lib) + `crates/cli` (bin); sem `allow(dead_code)`.
8. ✅ **CI no Windows** [M1.02]: matriz Windows + Linux com clippy `-D warnings`; selo no README.
9. ✅ **Sinais de teste** [M1.03]: `testsig.rs` com seno, ruído xorshift, degrau, impulso e `goertzel_db`.
10. ✅ **Parâmetros atômicos** [M1.04]: `AtomicF32` + `EngineParams` (ganho, teto, bypass); teste entre 2 threads.
11. ✅ **MeterBus** [M1.05]: `meter_bus.rs` sem trava; pico com `fetch_max` nos bits, RMS acumulado, `take()` zera; teste entre 2 threads.

> A tarefa 3 antiga (gate "olhar à frente") virou a 32. As antigas 5-14 (EQ, compressor, presets) estão no M3 do plano.

## Fila

### M1: Passthrough + ganho + medidores
12. ✅ **Limitador** [M1.06]: seno +12 dB não passa do teto.
13. ✅ **VoiceChain v1** [M1.07]: Ganho → Limitador; `set_target_db` só quando mudar.
14. ✅ **Teste de zero alocação** [M1.08]: `tests/no_alloc.rs` com alocador contador.
15. ✅ **Listar dispositivos** [M1.09]: entra o `cpal`; `vozen devices`.
16. ✅ **Detectar VB-Cable** [M1.10]: `find_virtual_cable` pura; teste com nomes falsos.
17. ✅ **Conversões** [M1.11]: entrelaçado ↔ mono, i16/u16 ↔ f32.
18. ✅ **Ring com deriva** [M1.12]: teste 48000 vs 48010 Hz.
19. ✅ **Passthrough cru** [M1.13]: captura → ring → saída; `run --input --output`.
20. ✅ **Cadeia no callback** [M1.14]: buffer pré-alocado; `--gain`.
21. ✅ **Medidor ASCII** [M1.15]: 20 Hz, entrada/saída, xruns.
22. ✅ **Comandos em tempo real** [M1.16]: stdin `g 6`, `b`, `q`.
23. ✅ **Render WAV** [M1.17]: `render in.wav out.wav --gain` com `hound`.
24. ✅ **Checar 48 kHz** [M1.18]: erro claro em pt-BR.
25. ✅ **Guia do Windows** [M1.19]: `docs/CONFIGURACAO-WINDOWS.md`.
26. **Fechar o M1** [M1.20]: medir latência, CHANGELOG, tag `v0.1.0`.

### M2: Supressão de ruído
27. ✅ **Framer 480** [M2.01]: atraso exato de 480 com blocos de 1/100/480/1000; integrado ao render WAV offline (duração/alinhamento preservados, 269,5x tempo real em release) e à captura ao vivo (identidade, zero alocação, bypass sem salto).
28. ✅ **Denoiser** [M2.02]: `nnnoiseless`; ruído grave de ambiente cai ≥ 20 dB no teste. Ruído branco cai 11 dB a -34 dBFS e só 3 dB a -25 dBFS.
29. ✅ **Intensidade alinhada** [M2.03]: intensidade 0 = entrada atrasada.
30. ✅ **Atraso interno do RNNoise** [M2.04]: 480 amostras; a cadeia toda soma 960 (20 ms).
31. ✅ **VAD no medidor** [M2.05]: a rede roda sempre, mesmo com a redução em 0.
32. ✅ **Gate com envelope + hold** [M2.06]: 100 Hz a -30 dBFS sem modulação; ataque de 2 ms; início de palavra testado em 8 posições dentro do quadro.
33. ✅ **Cadeia v2** [M2.07]: Framer → RNNoise → Gate → Ganho → Limitador; no_alloc verde. O ganho ficou depois do gate para que mudar o volume não mude o limiar.
34. ✅ **Controle na CLI** [M2.08]: `--noise 80`, `--gate -50`, stdin `n 80` e `p -50`, VAD no medidor.
35. ✅ **Janela mínima** [parte do M3]: `app/`.

36. ✅ **Soundpad** [M4]: `crates/engine/src/{pad,sound,record}.rs`, `app/src-tauri/src/pads.rs`, `app/ui/pads.js`.
37. **Sons no uso real**: chamada no Discord com outra pessoa ouvindo, jogo em tela cheia e atalho.

Depois da 34: seguir o M2 e o M3 do plano.
