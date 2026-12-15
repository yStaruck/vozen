# Leveza de vozen

Windows, base 6e48597. Mediana de tres execucoes com o medidor do kit, MB decimais. RAM pelo working set medio do PID, janela de 5 s para apps persistentes.

Render mono PCM16, 48 kHz, 120 s, +6 dB em 118.975 ms. 1008.6x (meta > 50x). CPU < 2% e RAM < 30 MB com stream ativo dependem de hardware.

Reproduzir na raiz de um worktree separado com ferramentas/base-rodada3.ps1 -App vozen do kit Codex. Compilar antes com cargo build --release --locked para Rust. Vozen requer Python. Crypto requer Node 26. CSV em ferramentas/medicoes no kit.
