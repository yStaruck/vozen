# M2.01 · Integrar o Framer ao stream depois de #28 e #29

## Contrato proposto
Uma instância por stream, criada antes da captura. Alimentar o Framer com mono f32 a 48 kHz depois da conversão e antes da cadeia de ganho e do limitador. A função de transformação recebe exatamente 480 amostras. Na primeira entrega offline, usar identidade. Manter o relógio do ring independente do quadro.
Nenhum lock, alocação, log ou espera no callback. Processar blocos vazios sem efeito. Reiniciar o estado ao trocar de dispositivo. Bypass mantém o mesmo atraso para evitar salto. No render offline, anexar 480 zeros, remover o prefixo silencioso e conservar a duração original. Em parada ao vivo, descartar a cauda sem bloquear a thread.

## Provas offline
- Impulso no índice 0 reaparece em 480. Verificar amostras 479 e 481, blocos alternados de 1, 479, 480, 481 e 1000 e cauda parcial.
- Comparar identidade com fluxo deslocado e ganho conhecido. Confirmar ausência de sinal residual depois de recriar o stream e independência entre instâncias.
- Repetir o teste de alocações com saída não silenciosa e simular falta de amostras, ring cheio e deriva de relógio. Atraso algorítmico de 10 ms não inclui o dispositivo.

## Commits previstos
1. Adaptador offline, testes de equivalência e drenagem.
2. Conectar a captura e validar contadores em callbacks sintéticos, com revisão B.
3. Medir antes e depois. Render acima de 50x. CPU abaixo de 2% e RAM abaixo de 30 MB exigem a tarefa 26 com hardware. Não habilitar RNNoise nesta etapa.
