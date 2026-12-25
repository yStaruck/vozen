# Vozen por dentro

Medidas, compilação e arquitetura. A página do produto está no [README](../README.md).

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

## Compilar

Com Rust estável e as ferramentas C++ do Visual Studio:

```powershell
powershell -File tools\compilar.ps1
.\app\src-tauri\target\release\vozen-app.exe
```

Para o instalador, rode antes `tools\vb-cable.ps1`, que baixa e confere o pacote oficial. O script de compilar tira do `.exe` os caminhos da sua máquina e confere isso. O [guia do Windows](CONFIGURACAO-WINDOWS.md) cobre o terminal, e [aqui](SAIDA-SEM-CABO.md) está por que ainda precisa do cabo, e se vale fazer um driver próprio.

## Ainda falta

Teste em chamadas longas com outras pessoas ouvindo, assinatura digital e bandeja.

## Arquitetura e segurança

`core` é o DSP puro, `engine` liga captura, reprodução e sons, `cli` tem os comandos de terminal e `app/` a janela. O áudio não sai do computador, o app não abre portas e o caminho de áudio não aloca memória nem usa trava. O volume vai até +40 dB: suba aos poucos. Mais em [Arquitetura](ARQUITETURA.md) e [DSP](DSP.md).

## Verificar e recriar a arte

As telas do README são do app real com uma voz sintética; os nomes dos aparelhos foram trocados por exemplos.

`cargo test --workspace --locked` roda os testes. A arte sai de `tools/arte.py` (Python 3.12, `pip install fonttools brotli`): o script cria uma voz sintética, passa por `vozen render --gain 12` e desenha o resultado. As fontes Inter e Barlow Condensed (OFL) ficam em `docs/arte/fontes` e viram contorno no SVG.

Para recriar as imagens do README: `node docs/vitrine/capturar.mjs`.
