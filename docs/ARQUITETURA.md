# Arquitetura

## Pipeline de áudio

```mermaid
flowchart LR
    MIC[Microfone] --> CAP[Captura WASAPI<br/>cpal]
    CAP --> RB1[(Ring buffer<br/>sem locks)]
    RB1 --> G[Ganho]
    G --> NS[RNNoise<br/>nnnoiseless]
    NS --> NG[Noise gate]
    NG --> EQ[Equalizador<br/>biquads]
    EQ --> C[Compressor]
    C --> L[Limitador]
    L --> OUT[Saída WASAPI<br/>dispositivo virtual]
    G -.-> M[Medidor<br/>pico / RMS]
    L -.-> M
    M -.->|atomics| UI[Interface Tauri]
    P[(Presets JSON)] -.-> UI
    UI -.->|parâmetros atômicos| G
```

Linhas contínuas: áudio. Linhas pontilhadas: controle e medição.

## Threads

| Thread | Função | Regras |
|--------|--------|--------|
| **Áudio (callback)** | Roda a cadeia de DSP | Sem alocação, sem locks, sem I/O, sem `println!` |
| **UI** | Janela, presets, medidor | Lê níveis e escreve parâmetros por atômicos |
| **Utilitária** | Carregar/salvar presets, listar dispositivos | Fora do caminho do áudio |

Regra de ouro: **o callback de áudio nunca espera por nada**. Isso evita estalos (glitches) e travamentos.

## Comunicação UI <-> áudio

- Parâmetros (ganho, limiar etc.): `AtomicU32` guardando `f32::to_bits`, lidos a cada bloco.
- Medidor: o áudio escreve pico e RMS em atômicos; a UI lê ~30 vezes por segundo.
- Troca de preset: a UI escreve todos os parâmetros; o DSP **suaviza** as mudanças (rampa de ~10 ms) para evitar cliques.

## Latência

O `cpal` usa só o modo **compartilhado** do WASAPI (modo exclusivo exigiria o crate `wasapi`, depois da v1). Metas realistas, ponta a ponta: **M1 ≤ 30 ms**, **M2 ≤ 40 ms** (com RNNoise), **monitor ≤ 45 ms**. Detalhes em `docs/PLANO-V1.md`.

- Buffer de 128 a 256 frames a 48 kHz (2,7 a 5,3 ms).
- RNNoise trabalha em quadros de **480 amostras** (10 ms a 48 kHz): acrescenta ~10 ms.
- Processar em `f32`, formato nativo do pipeline.

## Dispositivos

- Entrada: microfone escolhido pelo usuário (WASAPI).
- Saída: dispositivo virtual (VB-Cable, por exemplo). O app **não** instala drivers; documenta como configurar.
- Reamostragem: forçar 48 kHz quando possível; reamostrar com algoritmo simples se o dispositivo não suportar.

## Consumo

- Sem alocações no loop de áudio; buffers pré-alocados.
- RNNoise é leve (uma pequena rede GRU), cabe em poucos pontos percentuais de um núcleo.
- UI com WebView2 do sistema (Tauri); medidor sem animações pesadas.

## Estrutura de código

```
Cargo.toml                 # workspace
crates/
├── core/                  # vozen-core: DSP puro, sem I/O (testável em qualquer SO)
│   └── src/
│       ├── lib.rs
│       ├── dsp.rs         # ganho, GainSmoother, NoiseGate
│       ├── biquad.rs      # filtros (passa-altas; depois EQ)
│       └── meter.rs       # pico e RMS
└── cli/                   # vozen-cli: linha de comando
    └── src/main.rs
```

Planejado: `crates/engine` (cpal, threads, ring buffers) no M1 e `app/` (Tauri) no M3. Veja `docs/PLANO-V1.md`.
