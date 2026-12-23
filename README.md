<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/arte/dark-mobile.svg">
  <source media="(max-width: 600px)" srcset="docs/arte/light-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/arte/dark.svg">
  <img alt="Vozen: forma de onda de uma voz sintética processada pelo próprio motor com +12 dB. O limitador segura os picos no teto de -1 dBFS; o medidor de entrada chega ao vermelho e o de saída para antes." src="docs/arte/light.svg" width="100%">
</picture>

**Vozen** é um processador de microfone para Windows, em Rust: tira o ruído de fundo, ajusta o volume sem estalos, segura os picos antes que a voz distorça e entrega o resultado a outros apps pelo VB-Cable.

## Estado

A cadeia de voz é **redução de ruído (RNNoise) → gate → ganho com rampa de 10 ms → limitador de pico** (teto padrão de -1 dBFS), com atraso fixo de 20 ms, igual com o tratamento ligado ou em bypass. A forma de onda acima foi gerada só com ganho e limitador, com `vozen render`.

**Funciona**

- Janela mínima (Tauri 2): microfone, saída, ligar e desligar, redução de ruído, ganho, gate, comparação com o som original e medidores.
- Fluxo ao vivo no Windows, também pelo terminal, com detecção de voz no medidor.
- Dispositivos em 44,1 kHz e outras taxas comuns, convertidos para 48 kHz por dentro.
- Renderizar um WAV de 48 kHz pela mesma cadeia.

**Ainda não**

- Teste de qualidade e estabilidade longa com microfone real e VB-Cable.
- EQ, compressor, presets (os arquivos em `presets/` só descrevem o formato) e instalador.

A ordem dos marcos está no [roadmap](ROADMAP.md).

## Medidas

Feitas com fala sintetizada e dispositivos de áudio virtuais, sem microfone físico.

| O quê | Resultado |
|---|---|
| Redução no silêncio, ruído a -34 dB | ventoinha cerca de 40 dB, ruído rosa 37 dB, ruído branco 11 dB |
| Mudança no nível da voz | 0,3 dB |
| Atraso ponta a ponta | 74 ms (antes 97 a 100 ms), incluindo os dois dispositivos virtuais e a própria medição |
| Falhas de áudio | nenhuma em 3 rodadas de 20 s e uma de 120 s; com todos os núcleos ocupados, 1 em 3 rodadas de 20 s, no primeiro segundo |

O atraso no seu PC depende do microfone e da saída. A redução é fraca contra chiado branco alto, e em ambiente barulhento ela também abaixa consoantes fracas, como o "f" no começo da palavra.

## Experimentar

Com Rust estável e as ferramentas C++ do Visual Studio. A janela:

```sh
cargo run --release --manifest-path app/src-tauri/Cargo.toml
```

Pelo terminal, com o VB-Cable instalado à parte:

```sh
cargo run --release --bin vozen -- devices
cargo run --release --bin vozen -- run --input 0 --output 1 --noise 80 --gate -50
```

Confira os índices na lista de dispositivos e comece com o volume baixo. Durante o fluxo, `g 6` muda o ganho, `n 80` a redução de ruído, `p -50` o gate (`p off` desliga), `b` alterna o bypass e `q` encerra. O [guia do Windows](docs/CONFIGURACAO-WINDOWS.md) mostra a configuração completa.

Em arquivo, a entrada precisa ser WAV PCM16 ou float32 a 48 kHz; a saída é mono e precisa ser um arquivo novo:

```sh
cargo run --release --bin vozen -- render entrada.wav saida.wav --gain 6 --noise 80
```

## Arquitetura

Três crates: `core` tem o DSP puro (redução de ruído, gate, ganho, limitador, conversão de taxa, medidores), `engine` liga captura e reprodução por um buffer circular que compensa a deriva de relógio e só cresce depois de uma falha, e `cli` expõe `devices`, `run` e `render`. A janela fica em `app/`, em um workspace separado. O callback de áudio não aloca memória nem usa trava. Mais em [Arquitetura](docs/ARQUITETURA.md) e [DSP](docs/DSP.md).

## Segurança

O Vozen roda localmente, não abre portas e não envia áudio para lugar nenhum. O ganho vai até +40 dB: suba aos poucos, com fones fora do ouvido no primeiro teste. O VB-Cable é instalado separadamente e não é redistribuído aqui.

## Verificar e recriar a arte

`cargo test --workspace --locked` roda os testes. A arte sai de `tools/arte.py` (Python 3.12, `pip install fonttools brotli`): o script cria uma voz sintética, passa por `vozen render --gain 12` e desenha o resultado. As fontes Inter e Barlow Condensed (OFL) ficam em `docs/arte/fontes` e viram contorno no SVG.

[Roadmap](ROADMAP.md) · [Próximos passos](docs/PROXIMOS-PASSOS.md) · [Histórico](CHANGELOG.md)

Todos os direitos reservados. Veja a [licença](LICENSE).
