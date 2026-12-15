# Plano v1: Vozen

> Plano de implementação da versão 1.0. Uma tarefa = um commit pequeno, com teste.
> Escrito para quem não é especialista em áudio: cada decisão tem um "porquê" curto.
> Versões de crates conferidas em dez/2026; ao adicionar, use `cargo add <crate>` e confira o changelog.

## 0. Resumo em 1 minuto

| Marco | Entrega | Tarefas (~1/dia útil) | Tag |
|-------|---------|-----------------------|-----|
| **M0** | Fechar a fundação (PR #1, docs corrigidos) | 2 | - |
| **M1** | Passthrough mic → VB-Cable com ganho, limitador e medidor (CLI) | 20 | v0.1.0 |
| **M2** | Supressão de ruído (RNNoise) + gate melhorado | 11 | v0.2.0 |
| **M3** | "Estúdio": UI Tauri, monitor, EQ, compressor, A/B, presets | 29 | v0.3.0 |
| **M4** | Soundpad com atalhos globais | 13 | v0.4.0 |
| **M5** | Modvoz: pitch, formante, robô, rádio, eco, reverb | 13 | v0.5.0 |
| **M6** | Polimento, robustez e instalador | 12 | v1.0.0 |

Total: ~100 tarefas ≈ 5 meses em ritmo de 1 por dia útil. Cada commit compila e passa nos testes.

---

## 1. Decisões de arquitetura

### 1.1 Workspace com 4 crates

Por quê: separar o **DSP puro** (testável em qualquer SO, sem dispositivos) do **áudio real** (Windows/cpal) e da **interface** (Tauri).

```
vozen/
├── Cargo.toml                 # workspace virtual + [profile.release]
├── crates/
│   ├── core/                  # vozen-core: DSP, presets, parâmetros. Sem I/O.
│   │   ├── src/{lib, dsp, biquad, meter, testsig, params, limiter, gate, framer,
│   │   │        denoise, eq, dynamics, chain, mixer, preset}.rs + fx/ (modvoz)
│   │   └── tests/no_alloc.rs  # garante zero alocação no processamento
│   ├── engine/                # vozen-engine: cpal, threads, ring buffers, decodificação
│   └── cli/                   # vozen-cli: devices, run, render, bench
└── app/                       # Tauri (M3)
    ├── src-tauri/             # comandos IPC, estado, atalhos
    └── ui/                    # HTML/CSS/JS estáticos, sem bundler
```

### 1.2 Cadeia de áudio final

```mermaid
flowchart LR
    MIC[Microfone] --> CAP[Captura cpal<br/>mono f32 48 kHz]
    CAP --> G[Ganho<br/>com rampa]
    G --> FR[Framer 480]
    FR --> NS[RNNoise<br/>intensidade]
    NS --> GT[Gate]
    GT --> EQ[EQ<br/>até 8 bandas]
    EQ --> CMP[Compressor]
    CMP --> FX[Modvoz]
    FR -. sinal cru alinhado .-> AB{A/B}
    FX --> AB
    AB --> MIX((Mix))
    SP[Soundpad] --> MIX
    MIX --> LIM[Limitador master]
    LIM --> R1[(ring cabo)] --> OUT[CABLE Input<br/>VB-Cable]
    LIM --> R2[(ring monitor)] --> MON[Fone]
```

- **Ganho primeiro**: as etapas seguintes trabalham num nível bom.
- **RNNoise antes do gate**: com menos ruído, o gate abre e fecha com mais estabilidade.
- **Soundpad depois da voz**: senão o RNNoise "apagaria" a música.
- **Limitador por último**: nada passa do teto.
- **Framer sempre ativo** (RNNoise desligado = intensidade 0): a latência não muda ao ligar/desligar.

### 1.3 Modelo de threads

| Thread | Faz | Pode |
|--------|-----|------|
| Captura (cpal) | Converte para mono f32, roda `VoiceChain`, mixa soundpad, escreve nos rings | Só atômicos e rtrb. Nada de `Vec::push`, `Mutex`, `println!`, `unwrap()` |
| Saída cabo / monitor (cpal) | Lê do ring; falta de dado vira silêncio + contador de xrun | Idem |
| Controle | Dona dos `cpal::Stream` (podem não ser `Send`); recebe comandos por `mpsc` | Tudo |
| UI/Tauri, medidor, carregadora, faxineira | Trabalho "normal" | Tudo |

Receitas:
- **Parâmetro atômico** (`AtomicF32` sobre `AtomicU32`). Grupos de valores (banda de EQ) usam `eq_version: AtomicU32`.
- **Medidor**: para `f32 >= 0`, `AtomicU32::fetch_max(pico.to_bits())` guarda o maior pico sem lock.
- **Soundpad**: comandos por `rtrb`; sons terminados voltam por um ring de devolução para a thread faxineira fazer o `drop` (o áudio nunca libera memória).

### 1.4 Latência realista

| Etapa | Típico |
|-------|--------|
| Captura WASAPI (compartilhado) | ~10 ms |
| Ring buffer (folga) | 5-10 ms |
| Framer RNNoise (480 amostras) | 10 ms |
| RNNoise interno | a medir (M2.04) |
| Saída WASAPI | 10-20 ms |
| VB-Cable | 5-20 ms |

Metas: M1 ≤ 30 ms · M2 ≤ 40 ms · monitor ≤ 45 ms · atalho → som ≤ 50 ms · pitch HQ +40-80 ms (avisar na UI).
**Correção:** o cpal usa só o modo **compartilhado** do WASAPI; modo exclusivo exigiria o crate `wasapi` (pós-v1).

### 1.5 Preset v2 e configuração

**Preset** = som da voz (portável). **Config** = dispositivos, atalhos e sons desta máquina (`%APPDATA%\...\config.json`).

```json
{
  "schema_version": 2,
  "name": "Voz clara",
  "input_gain_db": 6.0,
  "noise_suppression": { "enabled": true, "engine": "rnnoise", "strength": 0.8 },
  "noise_gate": { "enabled": true, "threshold_db": -50.0, "attack_ms": 5.0, "release_ms": 150.0, "hysteresis_db": 4.0, "hold_ms": 50.0 },
  "eq": [{ "type": "highpass", "freq_hz": 90.0, "q": 0.707, "enabled": true }],
  "compressor": { "enabled": true, "threshold_db": -22.0, "ratio": 3.0, "attack_ms": 10.0, "release_ms": 120.0, "makeup_db": 3.0 },
  "limiter": { "enabled": true, "ceiling_db": -1.0, "release_ms": 50.0 },
  "voice_fx": { "enabled": false, "quality": "light", "pitch_semitones": 0.0, "formant_semitones": 0.0, "effect": { "type": "none" }, "mix": 1.0 }
}
```

Faixas validadas: ganho -20..+40 dB · `strength` 0..1 · EQ até 8 bandas (20..20000 Hz, ±24 dB, Q 0.1..10) · razão 1..20 · teto -12..0 dBFS · pitch/formante ±12 st · feedback do eco 0..0.9. Um teto de segurança em -0,1 dBFS fica sempre ativo.

### 1.6 UI (Tauri 2, sem bundler)

- `app/ui/` estática; `frontendDist: "../ui"`, `withGlobalTauri: true`. Sem npm no CI.
- Telas: **Início** (dispositivos, medidor, volume, ruído, monitor, A/B), **Estúdio**, **Modvoz**, **Soundpad**, **Configurações**.
- Comandos IPC: `list_devices`, `start_engine`/`stop_engine`, `set_param`, `get_state`, `subscribe_meters` (Channel a 30 Hz), `eq_response`, presets, `set_bypass`, soundpad, `set_hotkey`, `check_virtual_cable`.
- Lembrete: plugins do Tauri 2 precisam de permissão em `capabilities/default.json`.

### 1.7 Microfone virtual

**VB-Cable** (grátis, o usuário instala; **proibido redistribuir**). O app detecta "CABLE Input/Output", pré-seleciona e mostra os passos. Driver próprio/APO fica pós-v1.

---

## 2. Testes

| Nível | O quê |
|-------|-------|
| Unitário DSP | Sinais sintéticos (`testsig`) e Goertzel |
| Propriedades | Nada passa do teto, sem NaN, sem saltos ao mudar parâmetro |
| Zero alocação | `tests/no_alloc.rs` com alocador contador |
| Render offline | `vozen render in.wav out.wav --preset X` |
| Dispositivo real | Checklist manual por marco (30 min sem estalos, Discord, desconectar USB, CPU) |

## 3. CI

- `core` no Ubuntu: fmt, clippy `-D warnings`, testes, JSON dos presets.
- `windows-latest`: clippy + `cargo test --workspace --locked`.
- M6: `cargo-deny` e release por tag com instalador NSIS.

## 4. Licenças (projeto MIT)

cpal (Apache-2.0), rtrb, rubato, serde, tauri (MIT/Apache), nnnoiseless (BSD-3, manter copyright do RNNoise), symphonia (**MPL-2.0**: publicar só arquivos dela que modificarmos), signalsmith-stretch (MIT), DeepFilterNet (**confirmar licença dos pesos**), VB-Cable (**não redistribuir**). Não copiar código GPL. AAC pode ter patentes em alguns países (risco baixo).

---

## 5. Marcos

### M0: Fundação
1. **M0.1** Mesclar a PR #1 com merge commit e salvar este plano.
2. **M0.2** Alinhar docs (modo compartilhado, ordem RNNoise→Gate, latência, ROADMAP).

### M1: Passthrough + ganho + medidores (CLI) · crates `cpal`, `rtrb`, `anyhow`, `hound`
M1.01 workspace · M1.02 CI Windows + clippy · M1.03 `testsig` · M1.04 parâmetros atômicos · M1.05 `MeterBus` · M1.06 limitador · M1.07 `VoiceChain` v1 · M1.08 teste zero alocação · M1.09 listar dispositivos · M1.10 detectar VB-Cable · M1.11 conversões · M1.12 ring com deriva de relógio · M1.13 passthrough cru · M1.14 cadeia no callback · M1.15 medidor ASCII · M1.16 comandos no stdin · M1.17 render WAV · M1.18 checar 48 kHz · M1.19 guia do Windows · M1.20 medir latência, tag v0.1.0.
**Pronto quando:** 30 min sem estalos, Discord recebe a voz, ganho sem clique, CPU < 2% de um núcleo.

### M2: Supressão de ruído · crate `nnnoiseless`
Cuidados: escala ±32768; `process_frame` devolve VAD; descartar o 1º quadro; `DenoiseState::new()` fora do áudio.
M2.01 framer 480 · M2.02 denoiser · M2.03 intensidade com seco alinhado · M2.04 medir atraso interno · M2.05 VAD no medidor · M2.06 gate com envelope + hold (corrige o gate atual, que decide amostra a amostra) · M2.07 cadeia v2 · M2.08 CLI · M2.09 render com supressão · M2.10 benchmark · M2.11 spike DeepFilterNet, tag v0.2.0.
**Pronto quando:** teclado/ventilador reduzidos, CPU < 5%, latência ≤ 40 ms.

### M3: Estúdio · `serde`, `thiserror`, `tauri` 2, plugins dialog/log
DSP: peaking, shelves, `magnitude_db`, `EqChain`, envelope, compressor, A/B sem clique, cadeia completa.
Presets: parse, validação, schema v2 + migração, teste de todos os presets, aplicar/salvar, CLI.
Engine: saída de monitor, erros de dispositivo, carga de CPU.
App: scaffold, iniciar engine, medidores via Channel, sliders, estúdio, editor de EQ com curva, A/B, presets em `%APPDATA%`, config, assistente VB-Cable, bandeja, guia; tag v0.3.0.
**Pronto quando:** tudo pela janela, monitor ≤ 45 ms, presets persistem, RAM < 80 MB.

### M4: Soundpad · `symphonia`, `rubato`, `tauri-plugin-global-shortcut` 2.x
Mixer de 16 vozes · ring de devolução · decodificar wav/ogg/mp3 · mp4/m4a (AAC) · reamostrar p/ 48 kHz · limites e normalização · mix após a voz, antes do limitador · persistir banco · tela em grade · atalhos globais + parar tudo · modos reiniciar/sobrepor/alternar · volume master; tag v0.4.0.

### M5: Modvoz · DSP próprio + `signalsmith-stretch` (feature `hq-pitch`)
Linha de atraso · pitch leve · robô · rádio · eco · reverb (Freeverb) · etapa `VoiceFx` com crossfade · `voice_fx` no preset · pitch/formante HQ · tela Modvoz · presets (Robô, Rádio, Grave, Fininho, Caverna) · atalho; tag v0.5.0.

### M6: Polimento e instalador
Reamostragem em tempo real · reconexão · instância única + iniciar com o Windows · diagnóstico · assistente de primeira execução · cargo-deny + notices · instalador NSIS · release por tag · assinatura de código · manual · metas de RAM/CPU · v1.0.0.

### Depois da v1
DeepFilterNet, estéreo, WASAPI exclusivo, AGC, ducking, LUFS, streaming de sons longos, driver próprio.

## 6. Fluxo de trabalho

- Branch por marco; PR a cada 3-5 commits; **merge commit**, nunca squash.
- Cada commit passa em `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace`.
- Commits em inglês (Conventional Commits); corpo e PR em pt-BR.
- Com IA: uma tarefa por vez citando o ID ("faça a M1.06") e revisar o diff procurando alocação ou `unwrap` no áudio.
