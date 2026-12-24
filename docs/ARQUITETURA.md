# Arquitetura

## Pipeline de áudio

```mermaid
flowchart LR
    MIC[Microfone] --> CAP[Captura WASAPI<br/>cpal]
    CAP --> SR[Conversão<br/>para 48 kHz]
    SR --> NS[RNNoise<br/>nnnoiseless]
    NS --> NG[Noise gate]
    NG --> G[Ganho]
    G --> EQ[Equalizador<br/>biquads]
    EQ --> C[Compressor]
    C --> MX((Mistura))
    PAD[Sons<br/>já convertidos] -->|fila sem trava| MX
    MX --> L[Limitador]
    MX -.-> FONE[Seu fone]
    L --> RB1[(Ring buffer<br/>sem locks)]
    RB1 --> OUT[Saída WASAPI<br/>dispositivo virtual]
    SR -.-> M[Medidor<br/>pico / RMS]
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
- Saída: dispositivo virtual (VB-Cable, por exemplo). O app **não** instala drivers. `cable.rs` distingue cabo ausente, desativado e pronto pelo fabricante do driver, não pelo nome, e pode reativá-lo.
- Reamostragem: a cadeia roda sempre em 48 kHz. `resample.rs` converte outras taxas nos dois lados com um filtro polifásico (atraso abaixo de 1 ms, resíduo abaixo de -70 dB no teste).

## Sons (soundpad)

`sound.rs` lê e converte o arquivo, `pads.rs` (no app) cuida da biblioteca e dos atalhos e `pad.rs` toca. O som entra **depois** do tratamento da voz, senão a redução de ruído o apagaria, e **antes** do limitador, que segura a soma. O fone tem mistura e limitador próprios. A thread de áudio devolve os sons terminados por uma fila, para nunca liberar memória. Detalhes em [specs/soundpad.md](specs/soundpad.md).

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
│       ├── dsp.rs         # ganho, GainSmoother
│       ├── biquad.rs      # filtros (passa-altas; depois EQ)
│       └── meter.rs       # pico e RMS
└── cli/                   # vozen-cli: linha de comando
    └── src/main.rs
```

`crates/engine` tem o áudio real (cpal, ring buffer, taxas) e `app/` a janela Tauri, em um workspace próprio. Veja `docs/PLANO-V1.md`.
