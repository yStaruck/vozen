<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/arte/dark-mobile.svg">
  <source media="(max-width: 600px)" srcset="docs/arte/light-mobile.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/arte/dark.svg">
  <img alt="Vozen: forma de onda de uma voz sintética processada pelo próprio motor com +12 dB. O limitador segura os picos no teto de -1 dBFS; o medidor de entrada chega ao vermelho e o de saída para antes." src="docs/arte/light.svg" width="100%">
</picture>

**Vozen** cuida do que os outros ouvem de você no Discord, no jogo e na reunião. Tira o ruído, acerta o volume, segura os picos antes que a voz distorça e toca os seus sons na mesma conversa. Feito em Rust, para Windows.

### [⬇ Baixar para Windows](https://github.com/yStaruck/vozen/releases/latest)

Prévia gratuita · Windows 10 e 11 · sem conta e sem telemetria

<img src="docs/img/estudio.webp" alt="Tela Voz: predefinições à esquerda, o que o microfone ouve e o que os outros ouvem no centro, aparelhos e foco na voz à direita" width="100%">

## Voz

- **Predefinições:** Só limpar, Reunião, Jogo e Podcast. Para brincar: grave, aguda, robô, rádio, caverna, monstro e sussurro.
- **Foco na minha voz:** baixa quem conversa mais longe do microfone, com calibração de 5 segundos.
- **Estúdio:** redução de ruído (RNNoise), gate, corta-graves, graves, presença, brilho, compressor, controle do "s" e limitador.
- **Conferir:** antes e depois, gráfico do que entra e do que sai, e sua voz no fone.

## Sons

<img src="docs/img/sons.webp" alt="Tela Sons: categorias à esquerda, cartões com a forma de onda de cada som no centro, quem ouve e volumes à direita" width="100%">

Um soundpad na mesma janela. O som entra depois da limpeza da voz, então a redução de ruído não o apaga.

- **Seus arquivos:** arraste WAV, MP3, OGG ou FLAC para a janela. Uma pasta vira categoria. O original não é alterado.
- **Atalho em cada som,** com o jogo na frente. Ctrl+Alt+P para todos.
- **Quem ouve:** todos, só os outros ou só você, com volumes separados.
- **Volumes iguais:** sons altos e baixos ficam próximos. Se quiser, sua voz abaixa enquanto o som toca.
- **Gravar e cortar:** um trecho da sua voz ou do que o PC está tocando vira som, com corte, entrada e saída suaves e repetição.

<img src="docs/img/editar-som.webp" alt="Edição de um som: corte sobre a forma de onda, nome, categoria, atalho, volume e saída suave" width="100%">

**Calar** (Ctrl+Alt+M) corta só a sua voz. Os sons continuam até você parar.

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
| Som tocado na tela Sons, com o microfone calado | chega ao `CABLE Output` no mesmo tom e volume estável; ao pausar ou parar, silêncio |

**O que não resolve:** jogos com "aperte para falar" (segure a tecla enquanto o som toca), arquivos Opus, M4A e WMA, vozes ao mesmo tempo (a de trás passa junto), alguém falando tão alto quanto você, e voz de fundo nas pausas curtas (menos de 0,35 s) da sua fala. A redução de ruído é fraca contra chiado branco alto.

## Instalar

1. Baixe o instalador em [Releases](https://github.com/yStaruck/vozen/releases/latest). Ele instala só para você, sem pedir administrador.
2. Ele **ainda não tem assinatura digital**, então o Windows pode avisar. Confira o SHA-256 publicado com ele.
3. Se faltar o cabo virtual, que leva a voz aos outros programas, clique em **Instalar o VB-CABLE** e reinicie o computador. O pacote original vem junto, e essa parte pede administrador.
4. No Vozen, envie para **CABLE Input**; na chamada ou no jogo, escolha **CABLE Output** como microfone.
5. Se o cabo estiver instalado mas desativado, o Vozen mostra **Ativar o cabo**.
6. Se o som do PC sumir depois do VB-Cable, o Windows trocou a saída padrão. O Vozen avisa e abre a tela certa.

O [VB-CABLE](https://www.vb-cable.com) é da VB-Audio e é donationware: se for útil, contribua. Uso em empresa pede [licença da VB-Audio](https://vb-audio.com/Services/licensing.htm). Desinstalar o Vozen não remove o cabo.

O uso do Vozen segue o [contrato](app/src-tauri/EULA.txt).

## Compilar

Com Rust estável e as ferramentas C++ do Visual Studio:

```powershell
powershell -File tools\compilar.ps1
.\app\src-tauri\target\release\vozen-app.exe
```

Para o instalador, rode antes `tools\vb-cable.ps1`, que baixa e confere o pacote oficial. O script de compilar tira do `.exe` os caminhos da sua máquina e confere isso. O [guia do Windows](docs/CONFIGURACAO-WINDOWS.md) cobre o terminal, e [aqui](docs/SAIDA-SEM-CABO.md) está por que ainda precisa do cabo, e se vale fazer um driver próprio.

## Ainda falta

Teste em chamadas longas com outras pessoas ouvindo, assinatura digital e bandeja.

## Arquitetura e segurança

`core` é o DSP puro, `engine` liga captura, reprodução e sons, `cli` tem os comandos de terminal e `app/` a janela. O áudio não sai do computador, o app não abre portas e o caminho de áudio não aloca memória nem usa trava. O volume vai até +40 dB: suba aos poucos. Mais em [Arquitetura](docs/ARQUITETURA.md) e [DSP](docs/DSP.md).

## Verificar e recriar a arte

As telas acima são do app real com uma voz sintética; os nomes dos aparelhos foram trocados por exemplos.

`cargo test --workspace --locked` roda os testes. A arte sai de `tools/arte.py` (Python 3.12, `pip install fonttools brotli`): o script cria uma voz sintética, passa por `vozen render --gain 12` e desenha o resultado. As fontes Inter e Barlow Condensed (OFL) ficam em `docs/arte/fontes` e viram contorno no SVG.

Par do Vozen para a imagem: [Cam-men](https://github.com/yStaruck/cam-men), estúdio de webcam.

[Roadmap](ROADMAP.md) · [Próximos passos](docs/PROXIMOS-PASSOS.md) · [Histórico](CHANGELOG.md)

Todos os direitos reservados. Veja a [licença](LICENSE).
