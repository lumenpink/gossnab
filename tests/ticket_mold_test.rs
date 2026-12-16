//! Testes da aposentadoria do molde de criação de ticket
//! (gossnab#95 — spec-95).
//!
//! Aceite coberto: criar ticket pelo `gn` abre o editor sem o molde
//! antigo (buffer vazio na criação); o texto anterior de
//! retry/edição é preservado; nenhuma validação de formato nova
//! entra no `gn` — a higiene é dos validadores do lunokhod#25.

use gossnab::editor::{parse_ticket_buffer, ticket_initial_buffer};

#[test]
fn creation_buffer_starts_empty() {
    assert_eq!(
        ticket_initial_buffer(None),
        "",
        "criação de ticket abre o editor sem texto pré-preenchido"
    );
}

#[test]
fn retry_buffer_preserves_the_previous_text() {
    let previous = "# Meu ticket\n\nContexto que eu já escrevi.\n";
    assert_eq!(ticket_initial_buffer(Some(previous)), previous);
}

#[test]
fn the_old_mold_literal_is_gone_from_the_editor() {
    let source = include_str!("../src/editor.rs");
    assert!(
        !source.contains("resumo curto do ticket"),
        "o título-modelo do molde antigo não existe mais"
    );
    assert!(
        !source.contains("Descreva o contexto e critérios de aceite"),
        "a linha-guia do molde antigo não existe mais"
    );
}

// ---------- Fase 7: mutantes e fronteiras ----------

#[test]
fn explicit_empty_previous_is_empty_and_divan_template_survives() {
    assert_eq!(ticket_initial_buffer(Some("")), "");
    // O molde do Divan (prompts de IA) NÃO é o molde de ticket:
    // fora do escopo, segue existindo.
    let source = include_str!("../src/editor.rs");
    assert!(
        source.contains("format_divan_prompt_template"),
        "o template de prompt do Divan não foi tocado"
    );
}

#[test]
fn hand_written_comment_lines_still_parse_as_before() {
    // Linhas `//` escritas à mão continuam sendo ignoradas pelo
    // parser existente — comportamento antigo, não validação nova.
    let (title, _body) =
        parse_ticket_buffer("// nota minha\nfeat: titulo real\n\nCorpo.\n").expect("parseia");
    assert_eq!(title, "feat: titulo real");
}

#[test]
fn empty_buffer_is_still_refused_by_the_existing_parser() {
    // Nenhuma validação nova, nenhuma removida: salvar o editor sem
    // escrever nada continua não criando ticket — erro pré-existente
    // do parse_ticket_buffer, não checagem nova deste ticket.
    let err = parse_ticket_buffer("").expect_err("buffer vazio não vira ticket");
    assert!(err.contains("não pode ser vazio"), "erro: {}", err);
    // E um buffer escrito à mão, sem molde nenhum, parseia como antes.
    let (title, _body) = parse_ticket_buffer("fix: corrigir o treco\n\nDetalhes.\n")
        .expect("ticket escrito à mão parseia");
    assert_eq!(title, "fix: corrigir o treco");
}
