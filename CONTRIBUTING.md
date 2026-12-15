# Contribuindo com Vozen

Obrigado pelo interesse! Este projeto é mantido em ritmo tranquilo; mudanças pequenas e bem focadas são as melhores.

## Fluxo

1. Abra uma issue (bug ou sugestão) ou escolha uma tarefa em `docs/PROXIMOS-PASSOS.md`.
2. Crie uma branch curta: `feat/nome-curto` ou `fix/nome-curto`.
3. Faça **uma mudança por commit**, com mensagem em inglês no padrão Conventional Commits:
   - `feat: add dark mode toggle`
   - `fix: correct nav focus order`
   - `docs: explain deploy steps`
4. Rode as verificações locais antes de abrir o PR.
5. Abra o PR descrevendo o que mudou e por quê (pt-BR).

## Verificações locais


```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
for f in presets/*.json; do python3 -m json.tool "$f" > /dev/null; done
```

Mudanças no DSP precisam de teste unitário com sinal sintético e não podem alocar no caminho do áudio.

## Princípios

- Leve acima de tudo: sem dependências desnecessárias.
- Acessibilidade e desempenho não são opcionais.
- Documentação em pt-BR; comentários de código em inglês são aceitos.

## Licença

Este projeto não aceita contribuições externas no momento: o código é de uso exclusivo do autor (veja [LICENSE](LICENSE)). Sugestões e relatos de bugs são bem-vindos nas issues.
