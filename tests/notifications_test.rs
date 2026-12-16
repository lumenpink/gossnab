//! Testes das notificações de despacho (Ticket #85) com canais fake:
//! poster em memória, valores sintéticos, nenhuma rede, nenhum segredo.

use gossnab::models::DispatchRecord;
use gossnab::notifications::{
    ChannelKind, HttpPoster, NotificationConfig, NotificationEvent, Notifier, NotifyError,
    SilenceWindow,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

// Instantes (UTC) com deslocamento -180 (America/Sao_Paulo):
const LOCAL_NOON: i64 = 1_797_433_200; // 2026-12-16 12:00 local
const LOCAL_23H: i64 = 1_797_472_800; // 2026-12-16 23:00 local
const LOCAL_0130: i64 = 1_797_481_800; // 2026-12-17 01:30 local
const LOCAL_07H: i64 = 1_797_501_600; // 2026-12-17 07:00 local

type RecordedRequest = (String, Vec<(String, String)>, String);

#[derive(Default)]
struct FakePoster {
    requests: Mutex<Vec<RecordedRequest>>,
    fail_ntfy: bool,
}

impl HttpPoster for FakePoster {
    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> Result<u16, NotifyError> {
        if self.fail_ntfy && !url.contains("api.telegram.org") {
            return Err(NotifyError::Transport("falha sintética".to_string()));
        }
        self.requests
            .lock()
            .unwrap()
            .push((url.to_string(), headers.to_vec(), body.to_string()));
        Ok(200)
    }
}

impl FakePoster {
    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
    fn count_matching(&self, needle: &str) -> usize {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(u, _, _)| u.contains(needle))
            .count()
    }
    fn bodies(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .map(|(_, _, b)| b.clone())
            .collect()
    }
}

fn synthetic_config_map() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "GOSSNAB_NTFY_URL".to_string(),
            "https://ntfy.example".to_string(),
        ),
        ("GOSSNAB_NTFY_TOPIC".to_string(), "topico-teste".to_string()),
        (
            "GOSSNAB_NTFY_TOKEN".to_string(),
            "token-sintetico".to_string(),
        ),
        (
            "GOSSNAB_TELEGRAM_TOKEN".to_string(),
            "token-sintetico".to_string(),
        ),
        ("GOSSNAB_TELEGRAM_CHAT_ID".to_string(), "12345".to_string()),
        (
            "GOSSNAB_PUBLIC_URL".to_string(),
            "https://gossnab.example".to_string(),
        ),
    ])
}

fn notifier_with(poster: &Arc<FakePoster>, extra: &[(&str, &str)]) -> Notifier {
    let mut map = synthetic_config_map();
    for (k, v) in extra {
        map.insert(k.to_string(), v.to_string());
    }
    Notifier::from_map(&map, poster.clone())
}

fn failed_record() -> DispatchRecord {
    DispatchRecord {
        id: "disp-teste-1".to_string(),
        app: "lauda".to_string(),
        version: "1.4.0".to_string(),
        channel: "stable".to_string(),
        kind: "cd".to_string(),
        status: "failed".to_string(),
        error_message: Some("kn encerrou com erro sintético".to_string()),
        created_at: "2026-12-16T15:00:00Z".to_string(),
        updated_at: "2026-12-16T15:00:00Z".to_string(),
        ..Default::default()
    }
}

#[test]
fn failed_dispatch_generates_exactly_one_notification_per_channel() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);
    let event = NotificationEvent::dispatch_failed(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );

    let results = notifier.notify(&event, LOCAL_NOON);
    assert_eq!(results.len(), 2, "um resultado por canal");
    assert!(results.iter().all(|(_, r)| r.is_ok()));
    assert_eq!(poster.count(), 2);
    assert_eq!(poster.count_matching("ntfy.example/topico-teste"), 1);
    assert_eq!(poster.count_matching("api.telegram.org"), 1);
    assert!(poster
        .bodies()
        .iter()
        .any(|b| b.contains("disp-teste-1") && b.contains("/api/v1/dispatches/disp-teste-1")));

    // Dedup por dispatch_id: observar a mesma transição de novo não repete.
    let again = notifier.notify(&event, LOCAL_NOON);
    assert!(again.is_empty());
    assert_eq!(poster.count(), 2);
}

#[test]
fn common_success_generates_zero_notifications() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);
    let mut rec = failed_record();
    rec.status = "success".to_string();
    rec.kind = "bump".to_string();
    let event = NotificationEvent::dispatch_succeeded(&rec, false, LOCAL_NOON);
    let results = notifier.notify(&event, LOCAL_NOON);
    assert!(results.is_empty());
    assert_eq!(poster.count(), 0);
    // Sucesso comum só alimenta o resumo agregado.
    assert_eq!(notifier.pending_success_count(), 1);
}

#[test]
fn external_success_only_notifies_when_configured() {
    let poster = Arc::new(FakePoster::default());
    let mut rec = failed_record();
    rec.status = "success".to_string();

    let off = notifier_with(&poster, &[]);
    let ev = NotificationEvent::dispatch_succeeded(&rec, true, LOCAL_NOON);
    assert!(off.notify(&ev, LOCAL_NOON).is_empty());
    assert_eq!(poster.count(), 0);

    let on = notifier_with(&poster, &[("GOSSNAB_NOTIFY_EXTERNAL_SUCCESS", "true")]);
    let results = on.notify(&ev, LOCAL_NOON);
    assert_eq!(results.len(), 2);
    assert_eq!(poster.count(), 2);
}

#[test]
fn silence_window_holds_push_and_flush_releases_it() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);
    let event = NotificationEvent::dispatch_failed(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_23H,
    );

    // Dentro da janela (23h local): registrado, push retido.
    let results = notifier.notify(&event, LOCAL_23H);
    assert!(results.is_empty());
    assert_eq!(poster.count(), 0);
    assert_eq!(notifier.held_count(), 1);

    // Ainda na janela (01:30 local): flush não libera.
    assert!(notifier.flush(LOCAL_0130).is_empty());
    assert_eq!(poster.count(), 0);
    assert_eq!(notifier.held_count(), 1);

    // Fim da janela (07:00 local): flush libera, 1 por canal.
    let flushed = notifier.flush(LOCAL_07H);
    assert_eq!(flushed.len(), 2);
    assert_eq!(poster.count(), 2);
    assert_eq!(notifier.held_count(), 0);
}

#[test]
fn one_channel_failure_does_not_block_the_other() {
    let poster = Arc::new(FakePoster {
        requests: Mutex::new(Vec::new()),
        fail_ntfy: true,
    });
    let notifier = notifier_with(&poster, &[]);
    let event = NotificationEvent::dispatch_failed(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );
    let results = notifier.notify(&event, LOCAL_NOON);
    assert_eq!(results.len(), 2);
    let ntfy = results
        .iter()
        .find(|(k, _)| *k == ChannelKind::Ntfy)
        .unwrap();
    let telegram = results
        .iter()
        .find(|(k, _)| *k == ChannelKind::Telegram)
        .unwrap();
    assert!(ntfy.1.is_err());
    assert!(telegram.1.is_ok());
    assert_eq!(poster.count_matching("api.telegram.org"), 1);
}

#[test]
fn repeated_failure_and_stuck_and_cycle_error_notify_once() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);

    let repeated = NotificationEvent::repeated_failure("lauda", "1.4.0", 3, LOCAL_NOON);
    assert_eq!(notifier.notify(&repeated, LOCAL_NOON).len(), 2);
    // Mesmo par (app, versão) não repete.
    assert!(notifier.notify(&repeated, LOCAL_NOON).is_empty());

    let stuck = NotificationEvent::dispatch_stuck(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );
    assert_eq!(notifier.notify(&stuck, LOCAL_NOON).len(), 2);

    let cycle = NotificationEvent::reconcile_cycle_error("forja indisponível", LOCAL_NOON);
    assert_eq!(notifier.notify(&cycle, LOCAL_NOON).len(), 2);
    assert_eq!(poster.count(), 6);
}

#[test]
fn success_summary_is_aggregated_into_one_notification_per_channel() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);
    let mut rec = failed_record();
    rec.status = "success".to_string();
    rec.kind = "bump".to_string();
    for id in ["disp-a", "disp-b"] {
        rec.id = id.to_string();
        let ev = NotificationEvent::dispatch_succeeded(&rec, false, LOCAL_NOON);
        assert!(notifier.notify(&ev, LOCAL_NOON).is_empty());
    }
    assert_eq!(poster.count(), 0);

    let flushed = notifier.flush(LOCAL_NOON);
    assert_eq!(flushed.len(), 2, "um resumo por canal, não um por sucesso");
    assert_eq!(poster.count(), 2);
    assert!(poster.bodies().iter().any(|b| b.contains('2')));
    assert_eq!(notifier.pending_success_count(), 0);
    // Segundo flush sem sucessos novos: nada.
    assert!(notifier.flush(LOCAL_NOON).is_empty());
    assert_eq!(poster.count(), 2);
}

#[test]
fn incomplete_channel_config_is_skipped_not_fatal() {
    let poster = Arc::new(FakePoster::default());
    let mut map = synthetic_config_map();
    map.remove("GOSSNAB_TELEGRAM_TOKEN");
    let notifier = Notifier::from_map(&map, poster.clone());
    let event = NotificationEvent::dispatch_failed(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );
    let results = notifier.notify(&event, LOCAL_NOON);
    assert_eq!(results.len(), 1, "só o ntfy, completo, fica ativo");
    assert_eq!(results[0].0, ChannelKind::Ntfy);
}

#[test]
fn silence_window_crossing_midnight() {
    let w = SilenceWindow::parse("22:00", "06:00").unwrap();
    assert!(w.contains(23 * 60));
    assert!(w.contains(0));
    assert!(w.contains(5 * 60 + 59));
    assert!(!w.contains(6 * 60));
    assert!(!w.contains(12 * 60));
    assert!(SilenceWindow::parse("25:00", "06:00").is_none());
}

#[test]
fn config_defaults_match_the_house_policy() {
    let cfg = NotificationConfig::from_map(&BTreeMap::new());
    assert_eq!(
        cfg.silence,
        SilenceWindow {
            start_min: 22 * 60,
            end_min: 6 * 60
        }
    );
    assert_eq!(cfg.utc_offset_min, -180);
    assert!(!cfg.notify_external_success);
    assert!(cfg.public_url.is_none());
}

// ---- Fronteiras (ph7) ----

#[test]
fn channel_request_formats_match_esporo_shape() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);
    let event = NotificationEvent::dispatch_failed(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );
    notifier.notify(&event, LOCAL_NOON);
    let reqs = poster.requests.lock().unwrap();
    let ntfy = reqs
        .iter()
        .find(|(u, _, _)| u.contains("ntfy.example"))
        .unwrap();
    assert!(ntfy
        .1
        .iter()
        .any(|(k, v)| k == "Authorization" && v == "Bearer token-sintetico"));
    assert!(ntfy.1.iter().any(|(k, v)| k == "Priority" && v == "5"));
    assert!(ntfy.1.iter().any(|(k, _)| k == "Title"));
    let telegram = reqs
        .iter()
        .find(|(u, _, _)| u.contains("api.telegram.org"))
        .unwrap();
    let body: serde_json::Value = serde_json::from_str(&telegram.2).unwrap();
    assert_eq!(body["chat_id"], "12345");
    assert!(body["text"].as_str().unwrap().contains("disp-teste-1"));
}

#[test]
fn silence_same_day_window_and_invalid_config_fallback() {
    let w = SilenceWindow::parse("01:00", "05:00").unwrap();
    assert!(w.contains(60));
    assert!(w.contains(4 * 60 + 59));
    assert!(!w.contains(5 * 60));
    assert!(!w.contains(0));

    let mut map = synthetic_config_map();
    map.insert("GOSSNAB_SILENCE_START".to_string(), "xx".to_string());
    map.insert("GOSSNAB_SILENCE_END".to_string(), "06:00".to_string());
    let cfg = NotificationConfig::from_map(&map);
    assert_eq!(
        cfg.silence,
        SilenceWindow::default(),
        "config inválida cai no padrão 22h–06h"
    );
}

#[test]
fn external_success_is_also_held_by_silence() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[("GOSSNAB_NOTIFY_EXTERNAL_SUCCESS", "true")]);
    let mut rec = failed_record();
    rec.status = "success".to_string();
    let ev = NotificationEvent::dispatch_succeeded(&rec, true, LOCAL_23H);
    assert!(notifier.notify(&ev, LOCAL_23H).is_empty());
    assert_eq!(poster.count(), 0);
    assert_eq!(notifier.flush(LOCAL_07H).len(), 2);
    assert_eq!(poster.count(), 2);
}

#[test]
fn failed_and_stuck_for_same_dispatch_are_distinct_events() {
    let poster = Arc::new(FakePoster::default());
    let notifier = notifier_with(&poster, &[]);
    let failed = NotificationEvent::dispatch_failed(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );
    let stuck = NotificationEvent::dispatch_stuck(
        &failed_record(),
        notifier.detail_url("disp-teste-1").as_deref(),
        LOCAL_NOON,
    );
    assert_eq!(notifier.notify(&failed, LOCAL_NOON).len(), 2);
    assert_eq!(notifier.notify(&stuck, LOCAL_NOON).len(), 2);
    assert_eq!(poster.count(), 4);
}
