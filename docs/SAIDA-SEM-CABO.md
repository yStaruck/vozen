# Sair tratado sem o VB-Cable: o que dá no Windows 11

Pesquisa de 22/12/2026. Nada aqui foi implementado nem testado. Preços e regras mudam: confira os links antes de decidir.

## Resumo

Um programa comum não consegue "tratar o próprio microfone USB". Para outro app (Discord, jogo, reunião) receber a voz tratada, o Windows precisa de um **driver de áudio** (um microfone virtual) ou de um **efeito instalado dentro do driver** (APO). Os dois exigem assinatura da Microsoft. Não encontrei, nas fontes consultadas, um jeito oficial de criar microfone virtual só com um programa.

## Opções

| | 1. Continuar com o VB-Cable | 2. Microfone virtual "Vozen" (driver próprio) | 3. APO no microfone USB |
|---|---|---|---|
| Como o usuário vê | Escolhe `CABLE Output` no Discord | Escolhe `Microfone Vozen` no Discord | Usa o próprio microfone USB, já tratado |
| Custo | Grátis para uso pessoal (donationware) | Certificado EV pago todo ano (algumas centenas de dólares) e trabalho de semanas | O mesmo do item 2, mais manutenção por modelo de microfone |
| Assinatura | Já vem assinado pelo fabricante | Conta no programa de hardware da Microsoft, só para organização, com certificado EV | A mesma do item 2 |
| Risco | Baixo | Médio a alto: código de kernel, um erro derruba o PC | Alto: roda dentro do serviço de áudio do Windows, um erro derruba o som de tudo |
| Quando | Hoje | Se o Vozen virar produto | Não recomendo |

### 1. VB-Cable, incluído ou não no instalador

A VB-Audio [permite distribuir o pacote do VB-CABLE](https://vb-audio.com/Services/licensing.htm) junto com um app, sem alterar o pacote, desde que o usuário saiba que é da VB-Audio, que é donationware e possa doar. Em empresas em que o usuário não vê o VB-Cable, é preciso comprar licenças (a página cita 3,61 EUR por unidade a partir de 100). Os modelos A+B e C+D não podem ser distribuídos.

Hoje a regra do projeto é não redistribuir. Mudar isso é decisão do dono.

### 2. Driver virtual próprio

- Ponto de partida: os exemplos [SysVAD](https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/sysvad-virtual-audio-device-driver-sample), da Microsoft, sob licença [MS-PL](https://github.com/microsoft/Windows-driver-samples/blob/main/LICENSE).
- Para assinar é preciso [registrar uma organização no programa de hardware](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/hardware-program-register) (conta Microsoft Entra ID, contato legal) com um [certificado EV](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs).
- A [assinatura por atestação](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation) serve no Windows 10 e 11, mas não permite publicar pelo Windows Update para o público.

Resolve o incômodo dos nomes `CABLE Input` e `CABLE Output` e permite instalar tudo junto. Não faz o microfone USB "virar" tratado: continua sendo um segundo microfone.

### 3. APO (Audio Processing Object)

É a única forma de o próprio microfone sair tratado. Um [APO](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/implementing-audio-processing-objects) é uma DLL que o Windows carrega dentro do processo de áudio, instalada por um pacote de driver e [registrada para um dispositivo específico](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/deploying-audio-processing-objects). No Windows 11 há [exigências novas de API](https://learn.microsoft.com/en-gb/windows-hardware/drivers/audio/windows-11-apis-for-audio-processing-objects).

- Sem assinatura válida, o APO só carrega com `DisableProtectedAudioDG=1`, que desliga uma proteção do Windows. **Não vamos fazer isso**, nem indicar ferramentas que peçam isso.
- Cada modelo de microfone precisa do seu pacote; atualização de driver ou do Windows pode desfazer.
- A janela precisaria conversar com o código que roda dentro do Windows.

## Recomendação

1. **Agora:** ficar com o VB-Cable. É grátis, assinado e já funciona com o app.
2. **Melhorar a experiência sem driver:** detectar o cabo (já faz), explicar em um passo (já faz) e, mais adiante, um botão que confere se o Discord está ouvindo o `CABLE Output`. Incluir o instalador dele é possível pela licença, se o dono quiser mudar a regra.
3. **Depois, só se o Vozen for distribuído para outras pessoas:** microfone virtual próprio (opção 2), quando houver empresa aberta e orçamento para o certificado.
4. **APO:** não fazer.
