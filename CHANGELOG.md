# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e [SemVer](https://semver.org/lang/pt-BR/).

## [Não lançado]

## [0.4.0-beta.1] - 2026-12-25

### Adicionado
- **Gravar**, ao lado de Calar: guarda em **Músicas\Vozen** o que os outros ouvem, a sua voz e os sons juntos, por até 11 horas. A aba **Gravação** mostra o tempo e a lista, para ouvir, renomear ou apagar.
- **Bandeja**: fechar a janela não desliga mais o Vozen. Para encerrar, clique com o botão direito no ícone e escolha **Fechar aplicativo**.
- **Volume automático**: a sua voz chega sempre na mesma altura, mesmo com o microfone baixo. Só aprende enquanto você fala, então a pausa não levanta o ruído, e não traz de volta quem o foco abaixou. Vem ligado; fica em **Limpeza**.
- No terminal, `--auto on` para o mesmo ajuste.

### Mudou
- O palco ganhou o nome da predefinição em destaque e acende na cor dela quando o Vozen está ligado. A onda ocupa o palco inteiro.
- Mesma aparência do Cam-men, o par do Vozen para a imagem.

## [0.2.1-beta.1] - 2026-12-25

### Corrigido
- **CABLE Output** não aparece mais na lista de microfones: ele devolve o que o Vozen envia e, como microfone, só dá silêncio.
- O microfone padrão do Windows já vem escolhido na primeira vez.
- Escolher o fone já liga **Ouvir minha voz**, e a escolha fica guardada. Em caixa de som, continua desligado até você pedir, para não apitar.

### Adicionado
- Embaixo de **Seu fone**, o app diz se a sua voz está saindo ali e, se não estiver, por quê.
- Aviso **Microfone sem som** quando nada chega do microfone por 4 segundos.

## [0.2.0-beta.1] - 2026-12-25

### Adicionado
- **Instalar o VB-CABLE** pelo Vozen: o pacote original da VB-Audio vem no instalador, é conferido arquivo por arquivo e só roda se você pedir.
- **Sons (soundpad):** biblioteca com categorias, busca e favoritos; WAV, MP3, OGG e FLAC por arquivo ou arrastando; atalho global por som; quem ouve (todos, só os outros, só eu) com volumes separados.
- Edição de cada som: corte sobre a forma de onda, volume, entrada e saída suaves, repetir.
- Gravar um trecho da sua voz ou do som do PC, que já abre para cortar.
- Igualar volumes, um som por vez, abaixar a voz enquanto toca, pausar e parar tudo (Ctrl+Alt+P).
- Seis sons próprios, gerados pelo Vozen.
- Barra de título na cor da interface, com os encaixes de janela do Windows 11.

### Alterado
- Calar corta só a voz. Os sons continuam, e a tela diz isso.
- "Seu fone" já começa na saída padrão do Windows.

### Corrigido
- O VB-Cable instalado mas desativado aparecia como "Falta o VB-Cable". Agora o Vozen reconhece os dois casos, também com o cabo renomeado, e oferece **Ativar o cabo**, mantendo a saída de som padrão.
- A lista de aparelhos se atualiza sozinha quando algo é ligado, desligado ou desativado.

## [0.1.0-beta.1] - 2026-12-24

Primeiro instalador público, por usuário e sem pedir administrador. Ainda sem assinatura digital.

### Adicionado em 24/12
- **Calar**: botão e atalho global Ctrl+Alt+M, com rampa curta para não estalar. O atalho pode ser desligado nas Configurações.
- O atraso mostrado agora é medido do microfone à saída. Antes a tela dizia 20 ms, que é só o tratamento.

### Corrigido em 24/12
- Com "Antes" ligado, a tela dizia que os outros ouviam a voz tratada. Eles ouvem a voz sem tratamento, e agora o texto diz isso.
- O aviso "O som falhou" não aparece mais por causa do tropeço normal de ligar.
- Abrir o Vozen de novo agora traz a janela já aberta para a frente. Antes, duas cópias mandavam a voz juntas para a mesma saída.
- Amostras inválidas (NaN, infinito ou enormes) de um WAV estragado ou de um microfone virtual não derrubam mais o programa.

### Adicionado em 23/12
- Pausas mais limpas: o chiado constante, que o RNNoise quase não tira, cai mais 15 dB entre as palavras, sem aumentar o atraso.
- Configurações (Ctrl+,): ligar sozinho ao abrir, tamanho da interface, janela na frente, animação de abertura e voltar ao padrão.
- Animação de abertura, que respeita "menos movimento" do Windows.
- Aviso quando o instalador do VB-Cable deixa o PC mudo, com atalho para o som do Windows.
- A janela nunca nasce maior que a tela, em qualquer resolução e escala.

### Adicionado em 22/12
- Foco na minha voz: expansor por nível relativo, com calibração de 5 segundos.
- Efeitos ao vivo (grave, aguda, robô, rádio, caverna, monstro, sussurro) com troca sem estalo.
- Voz de estúdio: corta-graves, graves, presença, brilho, compressor e controle do "s".
- Janela nova com predefinições, antes e depois, gráfico, e "Ouvir minha voz" em um segundo dispositivo.
- `tools/compilar.ps1`: compila sem levar caminhos da máquina para o `.exe`.

### Alterado
- Fila ao vivo de 20 ms (antes 43 ms). Ela cresce 5 ms a cada falha e volta depois de um tempo sem falhas.
- Os threads de áudio pedem prioridade "Pro Audio" ao Windows.
- Renomeado para Vozen. O executável agora se chama `vozen`.

### Adicionado
- Janela mínima em Tauri 2 (`app/`): dispositivos, ligar e desligar, redução de ruído, ganho, gate, comparação e medidores, com aviso quando falta o VB-Cable.
- Redução de ruído com RNNoise, de 0 a 100, ao vivo e no `render`.
- M2.05 · Detecção de voz no medidor.
- M2.06 · Gate por quadro com histerese, hold de 150 ms e leitura do quadro seguinte. Substitui o gate antigo, que decidia amostra a amostra.
- Conversão de taxa para dispositivos fora de 48 kHz, na entrada e na saída.
- M2.01 · Framer isolado com atraso de 480 amostras. Testado com blocos sintéticos. Ainda sem RNNoise ou integração ao callback.
- Documentação de arquitetura (pipeline em Mermaid), DSP e stack.
- Presets de exemplo: `voz-clara`, `podcast`, `jogo-noturno`.
- Esqueleto Rust com ganho, noise gate e medidor de pico/RMS, com testes.
- CI com `cargo fmt --check`, `cargo check`, `cargo test` e validação dos presets.
- `GainSmoother`: rampa de ganho de ~10 ms, sem estalos ao mudar o volume.
- `clamp_gain_db`: limita o ganho entre -20 e +40 dB.
- Filtro passa-altas (`Biquad::high_pass`) para cortar ronco e zumbido grave.
