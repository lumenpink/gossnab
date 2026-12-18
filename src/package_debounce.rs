//! Debounce de borda final para webhooks de pacote (Ticket #103).
//!
//! A CI publica os arquivos de um pacote em laço rápido, um webhook
//! `package` por arquivo. O dedup anterior despachava o `kn delivery`
//! no primeiro evento e descartava os seguintes dentro de 15s — o
//! delivery via a lista parcial e a entrega nascia incompleta.
//!
//! Aqui o evento apenas renova a janela do pacote: o despacho nasce
//! uma única vez, quando o pacote fica em silêncio pela janela
//! configurada (borda final). A lógica é pura em relação ao relógio —
//! quem chama passa o `Instant` — para ser testável sem sleeps.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Janela de silêncio padrão (a mesma ordem da antiga janela de dedup).
pub const DEFAULT_QUIET_WINDOW_SECS: u64 = 15;

/// Pacote aguardando a janela de silêncio fechar para ser despachado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPackageDispatch {
    pub app: String,
    pub version: String,
    pub pkg_type: String,
    pub channel: String,
    pub first_seen: Instant,
    pub last_seen: Instant,
    /// Quantos eventos da rajada foram agrupados neste despacho.
    pub events: u32,
}

/// Janela de silêncio configurada: `GOSSNAB_PACKAGE_DEBOUNCE_SECS`
/// (inteiro > 0); valor ausente ou inválido cai no padrão, sem
/// derrubar o daemon.
pub fn package_debounce_window() -> Duration {
    let secs = std::env::var("GOSSNAB_PACKAGE_DEBOUNCE_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|s| *s > 0)
        .unwrap_or(DEFAULT_QUIET_WINDOW_SECS);
    Duration::from_secs(secs)
}

/// Agrupador de eventos de pacote por `app:versão:tipo`.
#[derive(Debug)]
pub struct PackageDebouncer {
    quiet_window: Duration,
    pending: HashMap<String, PendingPackageDispatch>,
}

impl PackageDebouncer {
    pub fn new(quiet_window: Duration) -> Self {
        Self {
            quiet_window,
            pending: HashMap::new(),
        }
    }

    pub fn quiet_window(&self) -> Duration {
        self.quiet_window
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Registra um evento de pacote. Devolve `true` se é o primeiro
    /// evento da janela (pacote novo) e `false` se apenas renovou a
    /// janela de um pacote já pendente.
    pub fn note_event(
        &mut self,
        app: &str,
        version: &str,
        pkg_type: &str,
        channel: &str,
        now: Instant,
    ) -> bool {
        let key = format!("{}:{}:{}", app, version, pkg_type);
        match self.pending.get_mut(&key) {
            Some(entry) => {
                entry.last_seen = now;
                entry.events += 1;
                false
            }
            None => {
                self.pending.insert(
                    key,
                    PendingPackageDispatch {
                        app: app.to_string(),
                        version: version.to_string(),
                        pkg_type: pkg_type.to_string(),
                        channel: channel.to_string(),
                        first_seen: now,
                        last_seen: now,
                        events: 1,
                    },
                );
                true
            }
        }
    }

    /// Remove e devolve os pacotes cuja janela de silêncio fechou
    /// (`now - last_seen >= janela`). Cada pacote sai uma única vez.
    pub fn take_due(&mut self, now: Instant) -> Vec<PendingPackageDispatch> {
        let window = self.quiet_window;
        let due_keys: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, p)| now.duration_since(p.last_seen) >= window)
            .map(|(k, _)| k.clone())
            .collect();
        let mut due: Vec<PendingPackageDispatch> = due_keys
            .iter()
            .filter_map(|k| self.pending.remove(k))
            .collect();
        // Ordem determinística: quem chegou primeiro, despacha primeiro.
        due.sort_by_key(|p| p.first_seen);
        due
    }
}

impl Default for PackageDebouncer {
    fn default() -> Self {
        Self::new(package_debounce_window())
    }
}
