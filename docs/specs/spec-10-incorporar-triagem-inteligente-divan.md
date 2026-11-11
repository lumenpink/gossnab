# Especificação Técnica: Incorporar Triagem Inteligente Divan (Ticket #10)

## 1. Contexto e Motivação
A triagem de demandas e quebra assistida por modelos generativos (Gemini e Ollama) residia anteriormente no `cccp`. Como o `cccp` deve ser um maestro de ciclo local sem dependências de infraestrutura de inteligência artificial ou chamadas externas de LLM, o assistente conversacional e analisador semântico de tickets `divan` (`gossnab divan` / `gossnab triage`) foi incorporado ao `gossnab`.

## 2. Decisões Arquiteturais e Alternativas Descartadas (Para a Natasha)
- **Isolamento de Credenciais e Multi-Provedor:**
  - *Decisão:* Criar `src/ai.rs` com suporte a `AiProvider::Gemini` e `AiProvider::Ollama`, priorizando variáveis de ambiente isoladas do ecossistema (`GOSSNAB_GEMINI_TOKEN`, `GEMINI_API_KEY`, etc.).
  - *Alternativa descartada:* Chamar bibliotecas proprietárias pesadas de Python ou Node. Descartada pois o gossnab utiliza cliente HTTP puro e determinístico via `ureq` para endpoints REST do Gemini e da API local do Ollama (`/api/generate`).
  - *Alternativa descartada:* Obrigação de interação gráfica (TUI complexa). Descartada para permitir tanto uso interativo no terminal quanto automação em pipelines de triagem com `--create` para criação direta na forja.

## 3. Resultados da Execução
- Adição do módulo `src/ai.rs` com extração de tickets estruturados em JSON (`DecomposedTicket`).
- Suporte a `gossnab divan <prompt>` e alias `gossnab triage <prompt>` com flags `--provider`, `--model` e `--create`.
- Suíte de testes unitários e de CLI em `tests/ai_divan_test.rs`.
