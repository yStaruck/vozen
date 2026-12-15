<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/arte/dark-mobile.svg">
  <source media="(max-width: 600px)" srcset="docs/arte/light-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/arte/dark.svg">
  <img alt="Vozen: forma de onda de uma voz sintética processada pelo próprio motor com +12 dB. O limitador segura os picos no teto de -1 dBFS; o medidor de entrada chega ao vermelho e o de saída para antes." src="docs/arte/light.svg" width="100%">
</picture>

**Vozen** é um processador de microfone para Windows, em Rust: aplica ganho sem estalos e segura os picos antes que a voz distorça, e entrega o resultado a outros apps pelo VB-Cable.

## Estado

A cadeia de voz v1 é **ganho com rampa de 10 ms → limitador de pico** (ataque instantâneo, teto padrão de -1 dBFS). A forma de onda acima foi gerada por essa cadeia, com `vozen render`.

**Funciona**

- Renderizar um WAV pela cadeia de voz (testado com sinais sintéticos).
- Fluxo ao vivo no Windows, com ganho e bypass pelo teclado e medidor de pico.
- Listar dispositivos e achar a saída do VB-Cable.

**Ainda não**

- Medir latência, estabilidade e qualidade auditiva com microfone real.
- Supressão de ruído, EQ, compressor e a janela do app.
- Presets: os arquivos em `presets/` descrevem o formato, mas o programa ainda não os lê.

O núcleo também tem noise gate e filtro passa-altas, com testes, ainda fora da cadeia. A ordem dos marcos está no [roadmap](ROADMAP.md).

## Experimentar

Com Rust estável. O WAV de entrada precisa ser PCM16 ou float32 a 48 kHz; a saída é mono e precisa ser um arquivo novo.

```sh
cargo run --release --bin vozen -- render entrada.wav saida.wav --gain 6
```

Ao vivo, no Windows, com o VB-Cable instalado à parte:

```sh
cargo run --release --bin vozen -- devices
cargo run --release --bin vozen -- run --input 0 --output 1 --gain 6
```

Confira os índices na lista de dispositivos e comece com o volume baixo. Durante o fluxo, `g 6` muda o ganho, `b` liga e desliga o bypass e `q` encerra. O [guia do Windows](docs/CONFIGURACAO-WINDOWS.md) mostra a configuração completa.

## Arquitetura

Três crates: `core` tem o DSP puro (ganho, limitador, medidores, parâmetros atômicos), `engine` liga captura e reprodução por um buffer circular com compensação de deriva de relógio, e `cli` expõe `devices`, `run` e `render`. O callback de áudio é escrito para não alocar memória nem usar trava. Mais em [Arquitetura](docs/ARQUITETURA.md) e [DSP](docs/DSP.md).

## Segurança

O Vozen roda localmente, não abre portas e não envia áudio para lugar nenhum. O ganho vai até +40 dB: suba aos poucos, com fones fora do ouvido no primeiro teste. O VB-Cable é instalado separadamente e não é redistribuído aqui.

## Verificar e recriar a arte

`cargo test --workspace --locked` roda os testes. A arte sai de `tools/arte.py` (Python 3.12, `pip install fonttools brotli`): o script cria uma voz sintética, passa por `vozen render --gain 12` e desenha o resultado. As fontes Inter e Barlow Condensed (OFL) ficam em `docs/arte/fontes` e viram contorno no SVG.

[Roadmap](ROADMAP.md) · [Próximos passos](docs/PROXIMOS-PASSOS.md) · [Histórico](CHANGELOG.md)

Todos os direitos reservados. Veja a [licença](LICENSE).
