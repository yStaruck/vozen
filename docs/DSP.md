# DSP explicado de forma simples

Cada etapa recebe um bloco de amostras e devolve outro bloco. A ordem importa.

## 1. Ganho (gain)

Multiplica o sinal. Medido em **dB**: +6 dB dobra a amplitude, -6 dB reduz pela metade.

```
linear = 10^(dB / 20)
```

Use para o microfone chegar a um nível bom (picos perto de -12 dBFS), antes do resto.

## 2. Noise gate

Um "portão" que fecha quando o som está baixo demais (você não está falando) e abre quando você fala.

- **Limiar (threshold)**: nível em dB abaixo do qual o portão fecha.
- **Ataque**: quanto tempo leva para abrir (curto, ~5 ms, para não cortar o começo das palavras).
- **Olhar à frente**: a voz detectada no quadro seguinte (10 ms) já abre o portão.
- **Hold**: tempo aberto depois da última voz (150 ms), para não fechar entre sílabas.
- **Liberação (release)**: quanto tempo leva para fechar (~100-200 ms, para não picotar o fim).
- **Histerese**: abre num limiar e fecha um pouco abaixo, evitando abrir/fechar sem parar.

## 3. Supressão de ruído (RNNoise)

Uma pequena rede neural treinada para separar voz de ruído (teclado, ventilador, ar-condicionado). Trabalha em quadros de 480 amostras a 48 kHz. Parâmetro útil: **intensidade** (mistura entre sinal original e limpo).

Vem **antes do gate**: com o ruído já reduzido, o gate fica mais estável. O RNNoise espera amostras na escala ±32768 (não ±1.0) e acrescenta 10 ms (um quadro).

## 4. Equalizador (EQ)

Ajusta o volume por faixa de frequência usando filtros **biquad**:

| Filtro | Para que serve |
|--------|----------------|
| High-pass (80-100 Hz) | Remove rumble, vento e vibração de mesa |
| Low shelf | Aumenta/reduz graves de forma suave |
| Peaking (parametrico) | Realça ou corta uma faixa (ex.: -3 dB em 300 Hz tira o som de "caixa") |
| High shelf | Dá brilho ou suaviza chiado |

Voz típica: realce de presença em 3-5 kHz e corte leve em 200-400 Hz.

## 5. Compressor

Reduz a diferença entre sons fortes e fracos, deixando a voz mais constante.

- **Limiar**: a partir de quantos dB começa a comprimir.
- **Razão (ratio)**: 4:1 significa que 4 dB acima do limiar viram 1 dB.
- **Ataque/Liberação**: velocidade de resposta.
- **Make-up gain**: recupera o volume perdido ao comprimir.

## 6. Limitador

Um compressor extremo (razão infinita) como rede de segurança: nada passa de um teto, por exemplo -1 dBFS. Evita distorção e sustos em gritos.

## 7. Medidor

- **Pico**: maior valor absoluto no bloco. Mostra risco de estourar.
- **RMS**: média de energia. Mais próximo do que o ouvido percebe.
- Exibir em **dBFS** (0 dBFS é o máximo digital).

## Pausas mais limpas

O RNNoise é fraco contra chiado plano, e o próprio detector de voz dele se engana com esse som em 20 a 35% dos quadros. O `hush.rs` aprende até onde o ruído da sala sobe quando ninguém fala e baixa o que fica abaixo disso, até 18 dB na força máxima. Escuta 10 ms à frente, por isso não corta o começo das palavras nem acrescenta atraso. Sons claramente acima do ruído passam.

Medido em 23/12 com um ventilador de verdade no microfone da webcam (entrada a -25 dB RMS), do app até o VB-Cable:

| Predefinição | Saída |
|---|---|
| Só limpar | -47 dB |
| Podcast | -39 dB |
| Reunião | -59 dB |
| Jogo | -98 dB |

Com voz sintética sobre chiado constante de -40 dB, as pausas foram para -55 dB e a fala mudou 1 dB. Ruído em rajadas irregulares cai menos, cerca de 5 dB. Voz humana sobre ventilador ainda precisa ser avaliada de ouvido.

## Foco na minha voz

Um expansor que compara cada quadro de 10 ms com o nível da sua voz (calibrado, ou aprendido enquanto você fala). Acima de `sua voz - margem` passa inteiro; abaixo, é reduzido. Com força de 0 a 100%, a margem vai de 15 a 7 dB e a redução máxima de 8 a 32 dB. Fica aberto 350 ms depois da última sílaba forte e olha o quadro seguinte para não cortar o começo. Sem calibração, só começa a agir depois de ouvir 1 s de fala.

Não usa modelo novo: não adotei nem comparei nenhum separador de vozes por rede neural.

## Efeitos

- **Grave, aguda, monstro:** mudança de tom no tempo (linha de atraso que salta pelo período da voz, com cruzamento). Os formantes mudam junto, então soa como outra pessoa, não como a mesma cantando outra nota.
- **Sussurro:** predição linear mantém o formato da boca e troca as cordas vocais por ruído.
- **Robô, rádio, caverna:** modulação e pente, filtro de telefone com saturação, reverberação com eco.

## Ordem usada

```
RNNoise -> Foco -> Gate -> Pausas (`hush.rs`) -> Estúdio (corta-graves, EQ, "s", compressor) -> Efeito -> Ganho -> Limitador
```

O ganho vem depois do gate para que mudar o volume não mude o limiar; limitador por último para proteger a saída.

## Para saber mais

- RNNoise: <https://jmvalin.ca/demo/rnnoise/>
- Cookbook de biquads (Robert Bristow-Johnson), referência clássica para coeficientes de EQ.
