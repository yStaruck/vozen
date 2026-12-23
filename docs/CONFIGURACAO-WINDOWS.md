# Vozen no Windows

Use o terminal na raiz do projeto. Com Rust estável e as ferramentas C++ do Visual Studio, rode `cargo build --release --locked --bin vozen`. Os exemplos abaixo usam PowerShell.

## Primeiro teste sem microfone

```powershell
.\target\release\vozen.exe render entrada.wav saida.wav --gain 0
```

Escolha uma gravação de teste WAV a 48 kHz, PCM16 ou float32. A saída é mono PCM16 e precisa de um nome novo. Compare os arquivos em volume baixo. O render não mede a latência do áudio ao vivo.

## Pela janela

Rode `cargo run --release --manifest-path app/src-tauri/Cargo.toml`. Escolha o microfone e, em Enviar para, **CABLE Input**. Clique em **Ligar**. Se o VB-Cable não estiver instalado, a janela explica como instalar; o Vozen não baixa nem distribui o cabo. O restante deste guia usa o terminal.

## Seleção de dispositivos

1. Prefira 48000 Hz no formato padrão de cada dispositivo. O Vozen converte 44100 Hz e outras taxas comuns; se recusar a taxa, ele diz qual foi.
2. Execute `.\target\release\vozen.exe devices`. Os índices de entrada e saída começam em zero e são independentes. Confira de novo após reconectar dispositivos.
3. Use fones de ouvido ou um cabo virtual já disponível. Evite caixas próximas ao microfone. Com VB-Cable, a saída do Vozen é **CABLE Input**. No aplicativo de chamada selecione **CABLE Output** como microfone. O Vozen não instala nem distribui o cabo.
4. O instalador do VB-Cable troca a saída e o microfone padrão do Windows pelo cabo, e o PC fica mudo. Volte em Configurações, Sistema, Som. A janela do Vozen avisa quando isso acontece.
5. Escolha os índices corretos antes de iniciar. O exemplo usa a entrada 0 e a saída 1.

```powershell
.\target\release\vozen.exe run --input 0 --output 1 --gain 0
```

## Durante a execução

Digite um comando e pressione Enter. Use `g 6` para o ganho (−20 a +40 dB), `n 80` para a redução de ruído (0 a 100), `p -50` para o gate (`p off` desliga), `b` para alternar bypass com teto de segurança e `q` para fechar. `VOZ` aparece quando o detector ouve fala. IN e OUT mostram picos em dBFS antes e depois da cadeia, atualizados a cada 50 ms.

A saída só conta xruns após o primeiro bloco pronto. Na entrada, overflow conta uma vez por bloco recebido do Windows, independentemente do número de amostras perdidas. O consumidor reduz o ring cheio ao alvo. A abertura reconfere os nomes após buscar os índices. Nomes idênticos ainda podem ser ambíguos. Se continuar subindo, verifique a taxa e a carga do sistema. Se a entrada estiver muda, confira a permissão de microfone para apps de desktop e os índices. Se houver eco, desative monitoração duplicada. A validação com microfone físico ainda está pendente.
