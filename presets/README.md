# Presets do Vozen

Cada preset é um arquivo JSON. Todos os valores de nível usam **dB**, tempos em **ms** e frequências em **Hz**.

| Campo | Tipo | Descrição |
|-------|------|-----------|
| `schema_version` | inteiro | Versão do formato (atual: 1) |
| `name` | texto | Nome exibido |
| `description` | texto | Descrição curta |
| `input_gain_db` | número | Ganho de entrada (faixa sugerida: -20 a +40) |
| `noise_gate` | objeto | `enabled`, `threshold_db`, `attack_ms`, `release_ms`, `hysteresis_db` |
| `noise_suppression` | objeto | `enabled`, `engine` (`rnnoise`), `strength` (0.0 a 1.0) |
| `eq` | lista | Bandas: `type` (`highpass`, `lowshelf`, `peaking`, `highshelf`), `freq_hz`, `gain_db`, `q` |
| `compressor` | objeto | `enabled`, `threshold_db`, `ratio`, `attack_ms`, `release_ms`, `makeup_db` |
| `limiter` | objeto | `enabled`, `ceiling_db` |

Presets incluídos: `voz-clara`, `podcast`, `jogo-noturno`. Veja `docs/DSP.md` para entender cada parâmetro.
