<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/arte/dark-mobile.svg">
  <source media="(max-width: 600px)" srcset="docs/arte/light-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/arte/dark.svg">
  <img alt="Vozen: forma de onda de uma voz sintética processada pelo próprio motor com +12 dB. O limitador segura os picos no teto de -1 dBFS; o medidor de entrada chega ao vermelho e o de saída para antes." src="docs/arte/light.svg" width="100%">
</picture>

**Vozen** é um processador de microfone para Windows, em Rust: tira o ruído de fundo, ajusta o volume sem estalos, segura os picos antes que a voz distorça e entrega o resultado a outros apps pelo VB-Cable.

### [⬇ Baixar para Windows](https://github.com/yStaruck/vozen/releases/latest)

Prévia gratuita · Windows 10 e 11 · sem conta e sem telemetria

<img src="docs/img/estudio.webp" alt="Janela do Vozen: predefinições à esquerda, o que o microfone ouve e o que os outros ouvem no centro, foco na voz à direita" width="100%">

- **Predefinições:** Só limpar, Reunião, Jogo, Podcast e efeitos (grave, aguda, robô, rádio, caverna, monstro, sussurro).
- **Foco na minha voz:** baixa quem está conversando mais longe do microfone, com calibração de 5 segundos.
- **Limpeza e estúdio:** redução de ruído (RNNoise), gate, corta-graves, graves, presença, brilho, compressor, controle do "s" e limitador.
- **Calar:** Ctrl+Alt+M corta a sua voz com qualquer programa na frente, sem desligar.
- **Conferir:** antes e depois, gráfico do que entra e do que sai, e "Ouvir minha voz" no fone.

## Medidas

Com voz sintetizada e sala simulada, sem microfone físico. Recrie com `cargo run --release -p vozen-cli --example medir -- principal.wav distante.wav`.

| O quê | Resultado |
|---|---|
| Voz distante 16 dB abaixo, foco em 50% e 80% | baixa 19 dB e 27 dB; a sua perde 0,00 dB |
| Voz distante 12 dB abaixo, foco em 50% e 80% | baixa 7 dB e 17 dB |
| Você falando 10 dB mais baixo que na calibração | perde no máximo 0,04 dB |
| Atraso do tratamento | 20 ms fixos; efeitos de tom somam até 15 ms, sussurro 12 ms |
| Atraso do microfone à saída, em um PC real | 60 a 70 ms, mostrado na janela enquanto você fala; o cabo virtual e a chamada somam o deles |
| Processador | cerca de 1% de um núcleo |

**O que não resolve:** vozes ao mesmo tempo (a de trás passa junto), alguém falando tão alto quanto você, e voz de fundo nas pausas curtas (menos de 0,35 s) da sua fala. A redução de ruído é fraca contra chiado branco alto.

## Instalar

1. Baixe o instalador em [Releases](https://github.com/yStaruck/vozen/releases/latest). Ele instala só para você, sem pedir administrador.
2. Ele **ainda não tem assinatura digital**, então o Windows pode avisar. Confira o SHA-256 publicado com ele.
3. Instale o [VB-Cable](https://vb-audio.com/Cable), que leva a voz aos outros programas. No Vozen, envie para **CABLE Input**; na chamada ou no jogo, escolha **CABLE Output** como microfone.
4. Se o som do PC sumir depois do VB-Cable, o Windows trocou a saída padrão. O Vozen avisa e abre a tela certa.

O uso segue o [contrato](app/src-tauri/EULA.txt).

## Compilar

Com Rust estável e as ferramentas C++ do Visual Studio:

```powershell
powershell -File tools\compilar.ps1
.\app\src-tauri\target\release\vozen-app.exe
```

O script tira do `.exe` os caminhos da sua máquina e confere isso. O [guia do Windows](docs/CONFIGURACAO-WINDOWS.md) cobre o terminal, e [aqui](docs/SAIDA-SEM-CABO.md) está por que ainda precisa do cabo.

## Ainda falta

Teste em chamadas longas com outras pessoas ouvindo, assinatura digital, bandeja e soundpad.

## Arquitetura e segurança

`core` é o DSP puro, `engine` liga captura e reprodução, `cli` tem os comandos de terminal e `app/` a janela. O áudio não sai do computador, o app não abre portas e o caminho de áudio não aloca memória nem usa trava. O volume vai até +40 dB: suba aos poucos. Mais em [Arquitetura](docs/ARQUITETURA.md) e [DSP](docs/DSP.md).

## Verificar e recriar a arte

`cargo test --workspace --locked` roda os testes. A arte sai de `tools/arte.py` (Python 3.12, `pip install fonttools brotli`): o script cria uma voz sintética, passa por `vozen render --gain 12` e desenha o resultado. As fontes Inter e Barlow Condensed (OFL) ficam em `docs/arte/fontes` e viram contorno no SVG.

Par do Vozen para a imagem: [Cam-men](https://github.com/yStaruck/cam-men), estúdio de webcam.

[Roadmap](ROADMAP.md) · [Próximos passos](docs/PROXIMOS-PASSOS.md) · [Histórico](CHANGELOG.md)

Todos os direitos reservados. Veja a [licença](LICENSE).
