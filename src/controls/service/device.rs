//! Devices and detail lists owned by the Quick Controls service thread.

use super::*;
use super::read::read_again;

/// A battery search's answer: a search that found nothing keeps the last
/// good reading of the same device, rather than making it blink away.
pub(super) fn battery_after(last: Option<(String, Option<u8>)>, address: String, found: Option<u8>) -> Option<(String, Option<u8>)> {
    let kept = last.filter(|(a, _)| *a == address).and_then(|(_, p)| p);
    Some((address, found.or(kept)))
}

/// How often a connected device's battery is asked again.
const BT_BATTERY_SECS: u64 = 60;

impl Devices {
    /// The connected Bluetooth device and its battery when known. The
    /// battery is asked on another thread when the device changes, and
    /// again each minute.
    pub(super) fn connected_device(&mut self) -> Option<(String, Option<u8>)> {
        let (address, name) = bluetooth::connected()?;
        let stale = self.bt_asked.as_ref().is_none_or(|(a, at)| *a != address || at.elapsed().as_secs() >= BT_BATTERY_SECS);
        if stale && !self.bt_busy.swap(true, std::sync::atomic::Ordering::AcqRel) {
            self.bt_asked = Some((address.clone(), Instant::now()));
            let (slot, busy, asked) = (self.bt_battery.clone(), self.bt_busy.clone(), address.clone());
            crate::net::spawn("controls-battery", move || {
                let pct = bluetooth::battery_of(&asked);
                if let Ok(mut s) = slot.lock() {
                    *s = battery_after(s.take(), asked, pct);
                }
                busy.store(false, std::sync::atomic::Ordering::Release);
            });
        }
        let battery = self.bt_battery.lock().ok().and_then(|s| s.as_ref().filter(|(a, _)| *a == address).and_then(|(_, p)| *p));
        Some((name, battery))
    }

    pub(super) fn wifi(&mut self) -> Option<&Arc<Wifi>> {
        if self.wifi.is_none() {
            self.wifi = Wifi::open().map(Arc::new);
        }
        self.wifi.as_ref()
    }

    /// Re-reads the open page; `force` rescans Wi-Fi now.
    pub(super) fn refresh_list(&mut self, force: bool) {
        match self.detail {
            Some(DetailKind::Accessibility) => self.access = access::read(&mut self.procs),
            Some(DetailKind::Project) => self.project = project::current(),
            Some(kind) => {
                if let Some(list) = self.ask(kind, force) {
                    self.take(list);
                    self.list_ready = true;
                }
                return;
            }
            None => return,
        }
        self.list_ready = true;
    }

    /// Asks Windows for a page's list on a thread of its own: that can take
    /// long, and for Wi-Fi Windows may first ask the user for permission. The
    /// switches don't wait for it. None: not there yet.
    pub(super) fn ask(&mut self, kind: DetailKind, force: bool) -> Option<List> {
        if self.asked.as_ref().is_none_or(|(k, _)| *k != kind) {
            let job = self.reader(kind, force)?;
            let (tx, rx) = channel();
            log::debug(&format!("{kind:?} list asked"));
            crate::net::spawn("controls-list", move || {
                let at = Instant::now();
                let list = job();
                // A count only: the names are the user's.
                log::debug(&format!("{kind:?} list took {} ms, {} found", at.elapsed().as_millis(), list.len()));
                let _ = tx.send(list);
            });
            self.asked = Some((kind, rx));
            self.asked_at = Some(Instant::now());
        }
        let got = self.asked.as_ref()?.1.recv_timeout(Duration::from_millis(LIST_MS));
        if matches!(got, Err(RecvTimeoutError::Timeout)) {
            // Still waiting: an answer that comes late is still taken.
            self.list_slow = self.asked_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(SLOW_MS));
            return None;
        }
        self.asked = None;
        self.list_slow = false;
        got.ok()
    }

    pub(super) fn reader(&mut self, kind: DetailKind, force: bool) -> Option<Box<dyn FnOnce() -> List + Send>> {
        match kind {
            DetailKind::Wifi => {
                let Some(w) = self.wifi().cloned() else { return Some(Box::new(|| List::Wifi(Ok(Vec::new())))) };
                let scan = force || self.last_scan.is_none_or(|t| t.elapsed().as_secs() >= RESCAN_SECS);
                if scan {
                    self.last_scan = Some(Instant::now());
                }
                Some(Box::new(move || {
                    if scan {
                        w.scan();
                    }
                    List::Wifi(read_again(|| w.networks(), WIFI_TRIES, Duration::from_millis(WIFI_RETRY_MS)))
                }))
            }
            DetailKind::Bluetooth => Some(Box::new(|| {
                #[cfg(test)]
                std::thread::sleep(Duration::from_millis(tests::SLOW_LIST_MS.load(std::sync::atomic::Ordering::Relaxed)));
                List::Bluetooth(bluetooth::devices())
            })),
            DetailKind::Cast => Some(Box::new(|| List::Cast(network::cast_targets()))),
            DetailKind::Accessibility | DetailKind::Project => None,
        }
    }

    pub(super) fn take(&mut self, list: List) {
        let kind = list.kind();
        if !self.known.contains(&kind) {
            self.known.push(kind);
        }
        match list {
            List::Wifi(got) => {
                self.list_error = got.as_ref().err().cloned();
                self.networks = got.unwrap_or_default();
            }
            List::Bluetooth(l) => self.bt = l,
            List::Cast(l) => self.cast = l,
        }
    }
}

impl Devices {
    pub(super) fn new() -> Devices {
        let mut d = Devices {
            audio: Audio::new().ok(),
            display: Display::new(),
            radios: Radios::new(),
            procs: ProcReader::default(),
            brightness: None,
            detail: None,
            wifi: None,
            asked: None,
            asked_at: None,
            last_scan: None,
            networks: Vec::new(),
            bt: Vec::new(),
            access: AccessState::default(),
            project: None,
            cast: Vec::new(),
            list_ready: false,
            list_slow: false,
            list_error: None,
            bt_battery: Arc::new(std::sync::Mutex::new(None)),
            bt_asked: None,
            bt_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            known: Vec::new(),
        };
        d.brightness = d.display.brightness();
        d
    }
}
