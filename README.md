<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/arte/dark.svg">
  <img alt="Vozen" src="docs/arte/light.svg" width="100%">
</picture>

# Vozen

Ajuste o ganho do microfone e limite picos de voz no Windows.

O render offline foi testado com WAV sintético. A curva à esquerda mostra o sinal de entrada e a da direita mostra a saída com +6 dB e limitador. O fluxo ao vivo compilou. Latência, estabilidade e qualidade auditiva ainda dependem de equipamento.

## Renderizar um WAV

Com Rust estável, use PCM16 ou float32 a 48 kHz e escolha um arquivo de saída novo.

```sh
cargo run --release --bin vozen -- render entrada.wav saida.wav --gain 6
```

## Arquitetura e segurança

O núcleo Rust processa ganho e limite de pico. O motor liga captura e reprodução por um buffer circular. A CLI também permite listar dispositivos com `vozen devices`. Confira os índices e comece com volume baixo. O VB-Cable é instalado separadamente.

[Guia do Windows](docs/CONFIGURACAO-WINDOWS.md) · [DSP](docs/DSP.md) · [Próximos passos](docs/PROXIMOS-PASSOS.md)

## Verificar

Na raiz, rode `cargo test --workspace --locked`. Para recriar os SVGs, use `python tools/arte.py` com Python 3.12.

Todos os direitos reservados. Veja a [licença](LICENSE).
