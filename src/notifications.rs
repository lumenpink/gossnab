//! Notificações de despacho via ntfy e Telegram (Ticket #85).
//!
//! Quem emite é o Gossnab, ao observar a transição final do dispatch.
//! Desenho reaproveitado dos canais do Esporo (`lumen/esporo`,
//! `src/channels/`): cada canal monta seus pedidos HTTP de forma pura
//! (`build_requests`) e envia através da porta [`HttpPoster`]; a
//! configuração chega por mapa de ambiente, no mesmo formato.
//! Contrato permanente em `docs/dev/notificacoes.md`.
//!
//! Regras: dedup por `dispatch_id`; janela de silêncio configurável
//! (padrão 22h–06h) retém o push e libera ao fim da janela; falha de
//! um canal não bloqueia o outro nem o dispatch; sucesso comum nunca
//! notifica um a um — só alimenta o resumo agregado; sucesso unitário
//! só para entrega externa, quando habilitado. Segredos só via
//! env/config, nunca em código, log ou teste.

use crate::models::DispatchRecord;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    Ntfy,
    Telegram,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    DispatchFailed,
    RepeatedFailure,
    PhantomVersion,
    DispatchStuck,
    ReconcileCycleError,
    CommonSuccess,
    ExternalSuccess,
    SuccessSummary,
}

/// Evento de despacho pronto para notificação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEvent {
    pub kind: NotificationKind,
    pub dispatch_id: Option<String>,
    pub app: String,
    pub version: String,
    pub detail: String,
    pub detail_url: Option<String>,
    pub success_count: usize,
    pub at_unix: i64,
}

impl NotificationEvent {
    pub fn dispatch_failed(
        record: &DispatchRecord,
        detail_url: Option<&str>,
        at_unix: i64,
    ) -> Self {
        Self {
            kind: NotificationKind::DispatchFailed,
            dispatch_id: Some(record.id.clone()),
            app: record.app.clone(),
            version: record.version.clone(),
            detail: record
                .error_message
                .clone()
                .unwrap_or_else(|| "dispatch encerrou em falha".to_string()),
            detail_url: detail_url.map(str::to_string),
            success_count: 0,
            at_unix,
        }
    }

    pub fn dispatch_stuck(record: &DispatchRecord, detail_url: Option<&str>, at_unix: i64) -> Self {
        Self {
            kind: NotificationKind::DispatchStuck,
            dispatch_id: Some(record.id.clone()),
            app: record.app.clone(),
            version: record.version.clone(),
            detail: format!(
                "dispatch preso em '{}' além do limiar; recolhido como failed pelo reaper",
                record.status
            ),
            detail_url: detail_url.map(str::to_string),
            success_count: 0,
            at_unix,
        }
    }

    pub fn dispatch_succeeded(record: &DispatchRecord, external: bool, at_unix: i64) -> Self {
        Self {
            kind: if external {
                NotificationKind::ExternalSuccess
            } else {
                NotificationKind::CommonSuccess
            },
            dispatch_id: Some(record.id.clone()),
            app: record.app.clone(),
            version: record.version.clone(),
            detail: "dispatch concluído com sucesso".to_string(),
            detail_url: None,
            success_count: 0,
            at_unix,
        }
    }

    pub fn repeated_failure(app: &str, version: &str, failures: usize, at_unix: i64) -> Self {
        Self {
            kind: NotificationKind::RepeatedFailure,
            dispatch_id: None,
            app: app.to_string(),
            version: version.to_string(),
            detail: format!(
                "{} falhas de dispatch; teto de reconciliação atingido, pacote fora da elegibilidade",
                failures
            ),
            detail_url: None,
            success_count: 0,
            at_unix,
        }
    }

    pub fn phantom_version(app: &str, version: &str, age_secs: i64, at_unix: i64) -> Self {
        Self {
            kind: NotificationKind::PhantomVersion,
            dispatch_id: None,
            app: app.to_string(),
            version: version.to_string(),
            detail: format!(
                "VERSION na main ({}) sem pacote publicado na forja há {} min (versão fantasma)",
                version,
                age_secs / 60
            ),
            detail_url: None,
            success_count: 0,
            at_unix,
        }
    }

    pub fn reconcile_cycle_error(detail: &str, at_unix: i64) -> Self {
        Self {
            kind: NotificationKind::ReconcileCycleError,
            dispatch_id: None,
            app: String::new(),
            version: String::new(),
            detail: detail.to_string(),
            detail_url: None,
            success_count: 0,
            at_unix,
        }
    }

    fn success_summary(count: usize, at_unix: i64) -> Self {
        Self {
            kind: NotificationKind::SuccessSummary,
            dispatch_id: None,
            app: String::new(),
            version: String::new(),
            detail: format!(
                "{} dispatch(es) concluídos com sucesso desde o último resumo",
                count
            ),
            detail_url: None,
            success_count: count,
            at_unix,
        }
    }

    pub fn title(&self) -> String {
        match self.kind {
            NotificationKind::DispatchFailed => {
                format!(
                    "[Gossnab] dispatch {} falhou ({} {})",
                    self.dispatch_label(),
                    self.app,
                    self.version
                )
            }
            NotificationKind::RepeatedFailure => {
                format!("[Gossnab] falha repetida em {} {}", self.app, self.version)
            }
            NotificationKind::PhantomVersion => {
                format!(
                    "[Gossnab] versão fantasma em {} {} (sem pacote publicado)",
                    self.app, self.version
                )
            }
            NotificationKind::DispatchStuck => {
                format!(
                    "[Gossnab] dispatch {} preso ({} {})",
                    self.dispatch_label(),
                    self.app,
                    self.version
                )
            }
            NotificationKind::ReconcileCycleError => {
                "[Gossnab] erro no ciclo de reconciliação".to_string()
            }
            NotificationKind::CommonSuccess | NotificationKind::ExternalSuccess => {
                format!(
                    "[Gossnab] entrega externa concluída ({} {})",
                    self.app, self.version
                )
            }
            NotificationKind::SuccessSummary => "[Gossnab] resumo de despachos".to_string(),
        }
    }

    fn dispatch_label(&self) -> &str {
        self.dispatch_id.as_deref().unwrap_or("-")
    }

    /// Corpo em Markdown (o mesmo texto serve a todos os canais).
    pub fn body_markdown(&self) -> String {
        let mut body = format!("**{}**\n\n- Detalhe: {}", self.title(), self.detail);
        if let Some(id) = &self.dispatch_id {
            body.push_str(&format!("\n- Dispatch: `{}`", id));
        }
        if !self.app.is_empty() {
            body.push_str(&format!("\n- App: `{}` {}", self.app, self.version));
        }
        if let Some(url) = &self.detail_url {
            body.push_str(&format!("\n- Detalhe/log: {}", url));
        }
        body.push_str(&format!("\n- Instante (unix): {}", self.at_unix));
        body
    }

    /// Chave de deduplicação: por `dispatch_id` nos eventos de
    /// dispatch; por (app, versão) na falha repetida; eventos de ciclo
    /// e o resumo não deduplicam.
    fn dedup_key(&self) -> Option<String> {
        match self.kind {
            NotificationKind::DispatchFailed
            | NotificationKind::DispatchStuck
            | NotificationKind::ExternalSuccess => self
                .dispatch_id
                .as_ref()
                .map(|id| format!("{:?}:{}", self.kind, id)),
            NotificationKind::RepeatedFailure => {
                Some(format!("repeated:{}@{}", self.app, self.version))
            }
            NotificationKind::PhantomVersion => {
                Some(format!("phantom:{}@{}", self.app, self.version))
            }
            _ => None,
        }
    }

    fn is_failure_class(&self) -> bool {
        matches!(
            self.kind,
            NotificationKind::DispatchFailed
                | NotificationKind::RepeatedFailure
                | NotificationKind::PhantomVersion
                | NotificationKind::DispatchStuck
                | NotificationKind::ReconcileCycleError
        )
    }
}

/// Pedido HTTP já montado por um canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifyError {
    Transport(String),
    Status(u16),
    MissingConfig(String),
}

impl std::fmt::Display for NotifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotifyError::Transport(e) => write!(f, "erro de transporte: {}", e),
            NotifyError::Status(s) => write!(f, "canal respondeu HTTP {}", s),
            NotifyError::MissingConfig(k) => write!(f, "configuração ausente: {}", k),
        }
    }
}

impl std::error::Error for NotifyError {}

/// Porta de envio HTTP (domínio puro, GOST-27): produção usa ureq;
/// testes usam um poster fake em memória.
pub trait HttpPoster: Send + Sync {
    fn post(&self, url: &str, headers: &[(String, String)], body: &str)
        -> Result<u16, NotifyError>;
}

/// Poster real via ureq (bloqueante; quem chama de contexto async
/// despacha via `spawn_blocking`).
pub struct UreqPoster;

impl HttpPoster for UreqPoster {
    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> Result<u16, NotifyError> {
        let mut req = ureq::post(url);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        match req.send(body) {
            Ok(resp) => Ok(resp.status().as_u16()),
            Err(ureq::Error::StatusCode(code)) => Ok(code),
            Err(e) => Err(NotifyError::Transport(e.to_string())),
        }
    }
}

/// Contrato comum dos canais (mesmo formato do Esporo).
pub trait NotifyChannel: Send + Sync {
    fn kind(&self) -> ChannelKind;
    fn build_requests(&self, event: &NotificationEvent) -> Result<Vec<Request>, NotifyError>;
    fn send(&self, event: &NotificationEvent, poster: &dyn HttpPoster) -> Result<(), NotifyError> {
        for req in self.build_requests(event)? {
            let status = poster.post(&req.url, &req.headers, &req.body)?;
            if !(200..300).contains(&status) {
                return Err(NotifyError::Status(status));
            }
        }
        Ok(())
    }
}

/// Lê um valor de configuração do mapa, com erro explícito em vez de
/// pânico (mesma helper do Esporo).
pub fn required(cfg: &BTreeMap<String, String>, key: &str) -> Result<String, NotifyError> {
    cfg.get(key)
        .cloned()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| NotifyError::MissingConfig(key.to_string()))
}

/// Canal ntfy: `POST {url}/{topico}` autenticado, autohospedado no
/// obione (mesmo formato do Esporo).
#[derive(Debug, Clone)]
pub struct NtfyChannel {
    base_url: String,
    topic: String,
    token: String,
}

impl NtfyChannel {
    pub fn from_config(cfg: &BTreeMap<String, String>) -> Result<Self, NotifyError> {
        Ok(Self {
            base_url: required(cfg, "GOSSNAB_NTFY_URL")?
                .trim_end_matches('/')
                .to_string(),
            topic: required(cfg, "GOSSNAB_NTFY_TOPIC")?,
            token: required(cfg, "GOSSNAB_NTFY_TOKEN")?,
        })
    }
}

impl NotifyChannel for NtfyChannel {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Ntfy
    }

    fn build_requests(&self, event: &NotificationEvent) -> Result<Vec<Request>, NotifyError> {
        let priority = if event.is_failure_class() { "5" } else { "3" };
        Ok(vec![Request {
            url: format!("{}/{}", self.base_url, self.topic),
            headers: vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", self.token),
                ),
                ("Title".to_string(), event.title()),
                ("Priority".to_string(), priority.to_string()),
                ("Tags".to_string(), "gossnab,despacho".to_string()),
            ],
            body: event.body_markdown(),
        }])
    }
}

/// Canal bot de Telegram: `POST .../bot<token>/sendMessage` (mesmo
/// formato do Esporo). O token faz parte da URL por desenho da API;
/// ele chega só por configuração.
#[derive(Debug, Clone)]
pub struct TelegramChannel {
    token: String,
    chat_id: String,
}

impl TelegramChannel {
    pub fn from_config(cfg: &BTreeMap<String, String>) -> Result<Self, NotifyError> {
        Ok(Self {
            token: required(cfg, "GOSSNAB_TELEGRAM_TOKEN")?,
            chat_id: required(cfg, "GOSSNAB_TELEGRAM_CHAT_ID")?,
        })
    }
}

impl NotifyChannel for TelegramChannel {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Telegram
    }

    fn build_requests(&self, event: &NotificationEvent) -> Result<Vec<Request>, NotifyError> {
        Ok(vec![Request {
            url: format!("https://api.telegram.org/bot{}/sendMessage", self.token),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: serde_json::json!({
                "chat_id": self.chat_id,
                "text": event.body_markdown(),
            })
            .to_string(),
        }])
    }
}

/// Janela de silêncio (mesma política do Esporo): o incidente é
/// registrado na hora; só a entrega espera até o fim da janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SilenceWindow {
    pub start_min: u32,
    pub end_min: u32,
}

impl SilenceWindow {
    pub fn parse(start: &str, end: &str) -> Option<Self> {
        Some(Self {
            start_min: parse_hhmm(start)?,
            end_min: parse_hhmm(end)?,
        })
    }

    pub fn contains(&self, local_min: u32) -> bool {
        if self.start_min <= self.end_min {
            local_min >= self.start_min && local_min < self.end_min
        } else {
            // Janela que cruza a meia-noite (22h -> 06h).
            local_min >= self.start_min || local_min < self.end_min
        }
    }
}

impl Default for SilenceWindow {
    fn default() -> Self {
        Self {
            start_min: 22 * 60,
            end_min: 6 * 60,
        }
    }
}

fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some(h * 60 + m)
}

/// Minuto do dia local (0..1440) para um instante unix e um
/// deslocamento UTC em minutos (ex.: -180 para America/Sao_Paulo).
pub fn local_minute_of_day(unix: i64, utc_offset_min: i64) -> u32 {
    let local = unix + utc_offset_min * 60;
    let secs = local.rem_euclid(86_400);
    (secs / 60) as u32
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationConfig {
    pub silence: SilenceWindow,
    pub utc_offset_min: i64,
    pub notify_external_success: bool,
    pub public_url: Option<String>,
}

impl NotificationConfig {
    pub fn from_map(map: &BTreeMap<String, String>) -> Self {
        let silence = match (
            map.get("GOSSNAB_SILENCE_START"),
            map.get("GOSSNAB_SILENCE_END"),
        ) {
            (Some(s), Some(e)) => SilenceWindow::parse(s, e).unwrap_or_default(),
            _ => SilenceWindow::default(),
        };
        Self {
            silence,
            utc_offset_min: map
                .get("GOSSNAB_UTC_OFFSET_MIN")
                .and_then(|v| v.parse().ok())
                .unwrap_or(-180),
            notify_external_success: map
                .get("GOSSNAB_NOTIFY_EXTERNAL_SUCCESS")
                .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
                .unwrap_or(false),
            public_url: map
                .get("GOSSNAB_PUBLIC_URL")
                .cloned()
                .filter(|v| !v.trim().is_empty())
                .map(|v| v.trim_end_matches('/').to_string()),
        }
    }
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self::from_map(&BTreeMap::new())
    }
}

#[derive(Default)]
struct NotifierInner {
    seen: HashSet<String>,
    held: Vec<NotificationEvent>,
    success_count: usize,
}

/// Despachante de notificações: aplica dedup, silêncio e a política
/// de sucesso, e entrega por todos os canais coletando o resultado
/// por canal — a falha de um nunca bloqueia o outro.
pub struct Notifier {
    config: NotificationConfig,
    channels: Vec<Box<dyn NotifyChannel>>,
    poster: Arc<dyn HttpPoster>,
    inner: Mutex<NotifierInner>,
}

impl Default for Notifier {
    fn default() -> Self {
        Self::disabled()
    }
}

impl Notifier {
    pub fn new(
        config: NotificationConfig,
        channels: Vec<Box<dyn NotifyChannel>>,
        poster: Arc<dyn HttpPoster>,
    ) -> Self {
        Self {
            config,
            channels,
            poster,
            inner: Mutex::new(NotifierInner::default()),
        }
    }

    /// Notificador desligado (sem canais): nenhuma chamada de rede.
    pub fn disabled() -> Self {
        Self::new(
            NotificationConfig::default(),
            Vec::new(),
            Arc::new(UreqPoster),
        )
    }

    /// Monta a partir do ambiente do processo (daemon).
    pub fn from_env() -> Self {
        let map: BTreeMap<String, String> = std::env::vars().collect();
        Self::from_map(&map, Arc::new(UreqPoster))
    }

    /// Monta a partir de um mapa de configuração: canal com
    /// configuração incompleta é ignorado com aviso (sem segredo no
    /// aviso); os demais seguem ativos.
    pub fn from_map(map: &BTreeMap<String, String>, poster: Arc<dyn HttpPoster>) -> Self {
        let mut channels: Vec<Box<dyn NotifyChannel>> = Vec::new();
        match NtfyChannel::from_config(map) {
            Ok(ch) => channels.push(Box::new(ch)),
            Err(NotifyError::MissingConfig(key)) => {
                if map.keys().any(|k| k.starts_with("GOSSNAB_NTFY_")) {
                    eprintln!(
                        "★ [NOTIFICAÇÕES] canal ntfy ignorado: configuração incompleta ({})",
                        key
                    );
                }
            }
            Err(e) => eprintln!("★ [NOTIFICAÇÕES] canal ntfy ignorado: {}", e),
        }
        match TelegramChannel::from_config(map) {
            Ok(ch) => channels.push(Box::new(ch)),
            Err(NotifyError::MissingConfig(key)) => {
                if map.keys().any(|k| k.starts_with("GOSSNAB_TELEGRAM_")) {
                    eprintln!(
                        "★ [NOTIFICAÇÕES] canal Telegram ignorado: configuração incompleta ({})",
                        key
                    );
                }
            }
            Err(e) => eprintln!("★ [NOTIFICAÇÕES] canal Telegram ignorado: {}", e),
        }
        Self::new(NotificationConfig::from_map(map), channels, poster)
    }

    pub fn detail_url(&self, dispatch_id: &str) -> Option<String> {
        self.config
            .public_url
            .as_ref()
            .map(|base| format!("{}/api/v1/dispatches/{}", base, dispatch_id))
    }

    pub fn is_silent(&self, now_unix: i64) -> bool {
        self.config
            .silence
            .contains(local_minute_of_day(now_unix, self.config.utc_offset_min))
    }

    pub fn held_count(&self) -> usize {
        self.inner.lock().map(|i| i.held.len()).unwrap_or(0)
    }

    pub fn pending_success_count(&self) -> usize {
        self.inner.lock().map(|i| i.success_count).unwrap_or(0)
    }

    fn deliver(&self, event: &NotificationEvent) -> Vec<(ChannelKind, Result<(), NotifyError>)> {
        self.channels
            .iter()
            .map(|ch| (ch.kind(), ch.send(event, self.poster.as_ref())))
            .collect()
    }

    /// Registra um evento e entrega conforme a política. Retorna o
    /// resultado por canal; vazio quando o evento foi deduplicado,
    /// retido pelo silêncio ou é sucesso que não notifica.
    pub fn notify(
        &self,
        event: &NotificationEvent,
        now_unix: i64,
    ) -> Vec<(ChannelKind, Result<(), NotifyError>)> {
        // Sucesso comum nunca notifica um a um: só alimenta o resumo.
        // Sucesso externo sem habilitação segue a mesma regra.
        if event.kind == NotificationKind::CommonSuccess
            || (event.kind == NotificationKind::ExternalSuccess
                && !self.config.notify_external_success)
        {
            if let Ok(mut inner) = self.inner.lock() {
                inner.success_count += 1;
            }
            return Vec::new();
        }
        if self.channels.is_empty() {
            return Vec::new();
        }
        if let Some(key) = event.dedup_key() {
            if let Ok(mut inner) = self.inner.lock() {
                if !inner.seen.insert(key) {
                    return Vec::new();
                }
            }
        }
        if self.is_silent(now_unix) {
            eprintln!(
                "★ [NOTIFICAÇÕES] incidente registrado e push retido pela janela de silêncio: {}",
                event.title()
            );
            if let Ok(mut inner) = self.inner.lock() {
                inner.held.push(event.clone());
            }
            return Vec::new();
        }
        self.deliver(event)
    }

    /// Flush periódico: libera, em ordem, os pushes retidos pelo
    /// silêncio e emite o resumo agregado de sucessos (um por canal).
    pub fn flush(&self, now_unix: i64) -> Vec<(ChannelKind, Result<(), NotifyError>)> {
        if self.channels.is_empty() || self.is_silent(now_unix) {
            return Vec::new();
        }
        let (held, success_count) = match self.inner.lock() {
            Ok(mut inner) => (
                std::mem::take(&mut inner.held),
                std::mem::take(&mut inner.success_count),
            ),
            Err(_) => return Vec::new(),
        };
        let mut results = Vec::new();
        for event in &held {
            results.extend(self.deliver(event));
        }
        if success_count > 0 {
            let summary = NotificationEvent::success_summary(success_count, now_unix);
            results.extend(self.deliver(&summary));
        }
        results
    }
}

/// Notifica e registra em log o resultado por canal: a falha de um
/// canal nunca se propaga para quem disparou o evento.
pub fn notify_and_log(notifier: &Notifier, event: &NotificationEvent, now_unix: i64) {
    for (kind, result) in notifier.notify(event, now_unix) {
        if let Err(e) = result {
            eprintln!("★ [NOTIFICAÇÕES] falha ao notificar via {:?}: {}", kind, e);
        }
    }
}

/// Entrega um evento a partir de contexto async sem bloquear o
/// runtime: o poster real (ureq) é bloqueante, então a entrega roda
/// em `spawn_blocking`. Falhas são só registradas em log.
pub async fn notify_async(notifier: Arc<Notifier>, event: NotificationEvent) {
    let now = chrono::Utc::now().timestamp();
    let _ = tokio::task::spawn_blocking(move || {
        for (kind, result) in notifier.notify(&event, now) {
            if let Err(e) = result {
                eprintln!("★ [NOTIFICAÇÕES] falha ao notificar via {:?}: {}", kind, e);
            }
        }
    })
    .await;
}
