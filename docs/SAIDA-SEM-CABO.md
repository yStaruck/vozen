# Sair tratado sem o VB-Cable: vale fazer um driver próprio?

Revisado em 24/12/2026 com as páginas atuais da Microsoft e da VB-Audio. Nenhum driver foi escrito, instalado ou testado. Preços mudam: confira os links antes de decidir.

> **Decisão de 25/12/2026:** opção 2. O instalador leva o pacote original do VB-CABLE, com crédito e aviso de donationware, e a pessoa o instala por um botão.

## Resposta curta

**Faz sentido como ideia, mas não agora.** Escrever o driver é a parte menor. O que trava é a assinatura: a Microsoft só aceita uma organização, com certificado EV pago todo ano, e indica o caminho simples de assinatura apenas para testes. Enquanto isso, o VB-Cable faz o mesmo trabalho, já assinado.

## Por que precisa de driver

Discord, jogos e reuniões só enxergam microfones que o Windows lista, e quem cria um microfone na lista é um driver. Não encontrei um jeito oficial de um programa comum fazer isso.

## Opções

| | 1. VB-Cable separado (até 24/12) | 2. VB-Cable junto do instalador (atual) | 3. Microfone "Vozen" próprio | 4. Efeito dentro do microfone (APO) |
|---|---|---|---|---|
| No Discord, a pessoa escolhe | `CABLE Output` | `CABLE Output` | `Microfone Vozen` | o microfone dela |
| Custo | grátis | grátis, com o crédito exigido | certificado EV todo ano, mais o trabalho | o mesmo do 3 |
| Precisa de empresa | não | não | sim | sim |
| Se der errado | o som não chega | o som não chega | código de kernel: pode derrubar o PC | roda dentro do áudio do Windows: pode derrubar o som de tudo |

### Assinatura (opções 3 e 4)

- O [cadastro no programa de hardware](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/hardware-program-register) pede dados de empresa, administrador do Microsoft Entra ID, um contato que possa assinar por ela e um certificado EV. Sem o EV o pedido não é avaliado.
- A [assinatura por atestação](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings) dispensa os testes de laboratório e carrega no Windows 10 e 11, mas a página a descreve como "for testing purposes only" e não permite o Windows Update para o público.
- Para o público, a Microsoft recomenda passar pelos testes HLK. O próprio exemplo dela falha em alguns deles.
- Um certificado EV aparece entre [US$ 249 e US$ 349 por ano na SSL.com](https://www.ssl.com/certificates/ev-code-signing), que também vende para empresário individual registrado. A chave precisa ficar em aparelho ou nuvem aprovados. Se a Microsoft aceita o cadastro de um empresário individual, a página não diz: seria preciso perguntar.

### O driver em si (opção 3)

O ponto de partida seria o [SysVAD](https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/sysvad-virtual-audio-device-driver-sample/), exemplo da Microsoft. Ele não é um cabo: o microfone de exemplo entrega um tom fixo. Faltaria levar o som do Vozen até ele, tratar relógio, suspensão e troca de formato, instalador, atualização e retirada limpa. Testar exige outro computador, com proteções do Windows desligadas.

### APO (opção 4)

É a única forma de o próprio microfone sair tratado. Precisa ser [registrado para cada aparelho](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/deploying-audio-processing-objects) e uma atualização pode desfazer o registro. Sem assinatura, só carrega desligando uma proteção do Windows, o que o Vozen não vai fazer nem ensinar.

### VB-Cable junto do instalador (opção 2)

A [licença](https://vb-audio.com/Services/licensing.htm) permite distribuir o pacote do VB-CABLE sem alterações, com programa grátis ou pago, desde que a pessoa saiba que ele é da VB-Audio e que é donationware. Para empresas em que o usuário não vê isso, é preciso comprar licenças (3,61 EUR cada, a partir de 100). Os modelos A+B e C+D não podem ir junto. A instalação dele pede administrador; a do Vozen não.

## Recomendação

1. **Agora: opção 1.** O Vozen já reconhece o cabo mesmo desativado ou renomeado, e o reativa com um clique, sem administrador.
2. **Próximo passo, se instalar o cabo for o que mais trava as pessoas: opção 2.** É permitido, não custa nada e tira uma etapa. Depende de o dono mudar a regra de não redistribuir; um e-mail à VB-Audio antes evita dúvida.
3. **Opção 3 só quando as três forem verdade:** existe empresa aberta, há orçamento anual para o certificado e muita gente usando pede o nome "Vozen" na lista de microfones.
4. **Opção 4: não fazer.**
