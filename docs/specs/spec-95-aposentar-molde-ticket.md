# Spec 95 — Aposentar o molde de criação de ticket do `gn`

> Ticket: gossnab#95 (pacote de revisão da norma, macro lumen/gost#50)
> Pré-condição fechada: lumen/lunokhod#25 — os validadores de
> higiene de tickets existem (aceite ausente, agregador sem lista
> viva, dependência não declarada), e a higiene passa a ser deles.

## Problema

A criação de ticket pelo `gn` abre o editor (`editor::edit_ticket`)
com um molde fixo pré-preenchido: o título-modelo
`# feat(escopo): resumo curto do ticket` e a linha-guia
`// Descreva o contexto e critérios de aceite.`. Com os validadores
do lunokhod#25 julgando qualquer ticket malformado — venha ele de
quem vier, inclusive de quem não usa o `gn` —, o molde é redundante:
duplica em quem cria uma responsabilidade que agora é de quem
avalia.

## Desenho

- `edit_ticket` passa a abrir o editor com o buffer **vazio** na
  criação (`previous = None`), preservando o texto anterior nas
  repetições/edições (`previous = Some(..)`, comportamento atual dos
  chamadores em `src/ai.rs`).
- A decisão do buffer inicial vira peça pura testável:
  `editor::ticket_initial_buffer(previous: Option<&str>) -> &str`
  devolve o texto anterior ou `""` — nunca o molde.
- O literal do molde some de `src/editor.rs`.
- **Nenhuma validação nova de formato entra no `gn`**: o
  `parse_ticket_buffer` existente (título da primeira linha não
  comentada, corpo restante) não muda; ticket bem ou mal formado
  continua sendo julgado pelo lunokhod, não pelo `gn`.
- Fora do escopo: o molde do Divan (`format_divan_prompt_template`)
  é de prompts de IA, não de tickets — não é tocado. O
  redirecionamento do `cccp ticket` pro gossnab (cccp#199) também
  não muda: quem cria ticket é o `gn`, só perde o molde.

## Testes (`tests/ticket_mold_test.rs`)

1. `ticket_initial_buffer(None)` é a string vazia.
2. `ticket_initial_buffer(Some(texto))` devolve o texto, intacto
   (retry/edição preservados).
3. Regressão de fonte: o literal do molde antigo (título-modelo e
   linha-guia) não existe mais em `src/editor.rs`.
4. O buffer vazio continua sendo recusado pelo
   `parse_ticket_buffer` com o erro existente (nenhuma validação
   nova, nenhuma removida): quem salva sem escrever não cria
   ticket vazio.
