# Especificação Técnica: Incorporar Gestão de Forjas Remotas e Tickets (Ticket #9)

## 1. Contexto e Motivação
Como parte do alijamento de responsabilidades do `cccp` (que deve atuar estritamente como maestro local de ciclo DD-TDD e commits), a gestão de forjas remotas (Forgejo/Gambi, GitHub, Codeberg), credenciais de forja e comandos de ciclo de vida de tickets foram migrados para o `gossnab`, o órgão central de abastecimento e ecossistema.

## 2. Decisões Arquiteturais e Alternativas Descartadas (Para a Natasha)
- **Implementação Híbrida: Daemon e CLI Unificada:**
  - *Decisão:* Adicionar o binário `gossnab` (`src/bin/gossnab.rs`) e a CLI (`src/cli.rs`) ao projeto, permitindo a execução de `gossnab serve` para o daemon web e `gossnab ticket <list|create|close|comment|sync>` para automação local e em scripts.
  - *Alternativa descartada:* Manter o `gossnab` estritamente como serviço web/REST e forçar os clientes locais a fazerem requisições HTTP para um daemon local ou remoto para criar ou listar tickets. Descartada pois desenvolvedores trabalham frequentemente offline ou em repositórios remotos variados (GitHub, Codeberg, etc.) sem depender de um servidor local em execução contínua.
  - *Alternativa descartada:* Manter a dependência `git2` em C no gossnab para ler remotes. Descartada em favor de `std::process::Command::new("git")`, preservando a compilação do gossnab leve e desacoplada de bibliotecas nativas de baixo nível do Git.

## 3. Resultados da Execução
- Adição dos módulos `forges.rs`, `tickets.rs`, `cli.rs` e binário `gossnab`.
- Suporte a listagem, criação, fechamento, comentários e sincronização para `.antigravity/tickets.md`.
- Suíte de testes abrangente em `tests/forges_and_tickets_test.rs`.
