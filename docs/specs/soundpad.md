# Sons (soundpad)

Especificação própria, escrita a partir do que um usuário vê e do que os fabricantes publicam. Método: definir a função observável, escrever o comportamento que queremos e provar com medida. Nenhum programa de terceiros foi aberto, descompilado ou copiado (código, textos ou visual).

Fontes públicas: [página do Soundpad na Steam](https://store.steampowered.com/app/629520/Soundpad/) e [site da Leppsoft](https://www.leppsoft.com/soundpad/en/), lidas em 24/12/2026.

## O que deve acontecer

| Função | Comportamento no Vozen | Prova |
|---|---|---|
| Os outros ouvem o som | Sai na mesma saída da voz (`CABLE Input`) | Tom de 1 kHz tocado no app e medido em `CABLE Output` |
| O tratamento não apaga o som | Entra depois de ruído, gate, foco e ganho, antes do limitador | `crates/engine/tests/no_alloc.rs`, `pad.rs` |
| Quem ouve | Todos, só os outros ou só eu, com volumes separados | testes de `pad.rs` |
| Calar | Corta só a voz. Os sons continuam; `Parar sons` corta os sons | Medida em `CABLE Output` com o microfone calado |
| Atalho por som | Funciona com qualquer programa na frente. Letra sozinha é recusada, para não travar a digitação | teste de `pads.rs` e tecla real |
| Parar tudo | Botão e Ctrl+Alt+P, com saída curta para não estalar | tecla real |
| Um por vez ou sobrepor | Até 16 vozes juntas | testes de `pad.rs` |
| Igualar volumes | Leva cada som a -18 LUFS (BS.1770), sem passar de 0 dBFS no pico | teste de `pads.rs` |
| Abaixar a voz | De 0 a 30 dB enquanto um som toca para os outros | testes de `pad.rs` |
| Cortar, entrada e saída suaves, repetir | Guardados como marcas: o som inteiro continua disponível | testes de `pad.rs` e `pads.rs` |
| Gravar | A voz já tratada ou o som do PC, até 120 s | teste de `record.rs`; som do PC no app real |

## Arquivos

- Entram WAV, MP3, OGG (Vorbis) e FLAC, até 10 minutos. Viram mono de 48 kHz, 16 bits.
- O Vozen guarda uma cópia na pasta de dados do app. O arquivo original nunca é alterado.
- A lista é gravada em um arquivo novo e só então troca de lugar com a antiga. A versão anterior fica de reserva.

## Regras do áudio

- Ler, converter e medir acontece fora da thread de áudio. Ela recebe o som pronto por uma fila sem trava.
- A thread de áudio não aloca nem libera memória: os sons terminados voltam pela fila para serem liberados fora dela.

## Fora desta versão

- **Opus, M4A, AAC e WMA.** O decodificador usado (symphonia, MPL-2.0) não cobre Opus; os outros ficaram de fora de propósito.
- **Apertar sozinho a tecla de falar.** Em jogo com "aperte para falar", segure a tecla.
- **Gravar silêncio do PC.** O Windows não entrega nada quando nada toca, então as pausas longas saem da gravação.
