//! Runs every control on its own thread (WMI, DDC/CI and radios can take
//! tens of milliseconds) and reports the state back as `AppEvent::Controls`.
//! It only exists while the Quick Controls tab is open.

mod device;
mod read;
mod worker;

use std::cell::Cell;
use std::mem::discriminant;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use self::worker::run;
use super::audio::{AppVolume, Audio, Output, set_default_output};
use super::display::{Display, Screen};
use super::radios::{Kind, Radios};
use super::access::{self, AccessItem, AccessState};
use super::bluetooth::{self, BtDevice};
use super::project::{self, ProjectMode};
use super::wifi::{LOCATION_OFF, NEEDS_PASSWORD, Wifi, WifiNet};
use super::{network, nightlight, radios, system};
use crate::i18n::{tr, trf};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::support::Support;
use crate::proc::ProcReader;

#[derive(Clone, Debug, PartialEq)]
pub enum ControlAction {
    Volume(f32),
    /// One app's level: its program, 0..=1.
    AppVolume(String, f32),
    SpeakerMute(bool),
    OutputDevice(String),
    MicMute(bool),
    Brightness(f32),
    /// The brightness slider goes on to the next screen (#36).
    SwitchScreen,
    Wifi(bool),
    Bluetooth(bool),
    Airplane(bool),
    NightLight(bool),
    Hotspot(bool),
    Nearby(bool),
    EnergySaver(bool),
    LiveCaptions(bool),
    /// Open a Windows page or flyout.
    Open(&'static str),
    /// Press a shortcut (Win+K cast, Win+P project).
    Keys(&'static [u16]),
    /// The Wi-Fi or Bluetooth list opened (it's kept fresh) or closed.
    Detail(Option<DetailKind>),
    Rescan,
    WifiConnect(WifiNet),
    WifiDisconnect,
    /// Connect (true) or disconnect a paired headphone/speaker by address.
    BtConnect(String, bool),
    Access(AccessItem, bool),
    Project(ProjectMode),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetailKind {
    Wifi,
    Bluetooth,
    Accessibility,
    Project,
    Cast,
}

/// Everything the tab shows. `None` means the PC doesn't have that control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlsState {
    pub volume: Option<(f32, bool)>,
    pub outputs: Vec<Output>,
    /// The apps playing sound, each with its own level.
    pub apps: Vec<AppVolume>,
    pub mic_muted: Option<bool>,
    /// The chosen screen's brightness.
    pub brightness: Option<f32>,
    /// The screen the brightness slider changes, and how many can change.
    pub screen: Option<Screen>,
    pub screens: usize,
    pub wifi: Option<bool>,
    pub wifi_name: Option<String>,
    pub bluetooth: Option<bool>,
    /// The connected device's name and battery, while Bluetooth is on (#36).
    pub bt_connected: Option<(String, Option<u8>)>,
    pub airplane: Option<bool>,
    pub energy_saver: Option<bool>,
    pub live_captions: bool,
    pub night_light: Option<bool>,
    pub hotspot: Option<bool>,
    pub nearby: Option<bool>,
    /// (percent, charging); None on a PC without a battery.
    pub battery: Option<(u8, bool)>,
    /// The open list's rows (empty while no list is open).
    pub networks: Vec<WifiNet>,
    pub bt_devices: Vec<BtDevice>,
    pub access: AccessState,
    pub project: Option<ProjectMode>,
    pub cast_targets: Vec<String>,
    /// The open list has been read at least once.
    pub list_ready: bool,
    /// Windows has been asked for the page's list for long and not answered
    /// yet (its own Bluetooth page may be stuck too).
    pub list_slow: bool,
    /// How many of the panel's actions this already shows.
    pub answered: u64,
    /// Set when the last action could not be done.
    pub error: Option<String>,
}

/// Drops all but the newest value of each slider and switch, so a fast drag
/// applies only the latest position, and fast clicks only the last one.
pub fn coalesce(actions: Vec<ControlAction>) -> Vec<ControlAction> {
    use ControlAction as A;
    let mut out: Vec<A> = Vec::new();
    for a in actions {
        let same = |b: &A| discriminant(&a) == discriminant(b);
        let switch = matches!(
            a,
            A::SpeakerMute(_) | A::MicMute(_) | A::Wifi(_) | A::Bluetooth(_) | A::Airplane(_) | A::NightLight(_)
                | A::Hotspot(_) | A::Nearby(_) | A::EnergySaver(_) | A::LiveCaptions(_)
        );
        if let A::AppVolume(key, _) = &a {
            out.retain(|b| !matches!(b, A::AppVolume(k, _) if k == key));
        } else if matches!(a, A::Volume(_) | A::Brightness(_)) {
            out.retain(|b| !same(b));
        } else if switch && out.last().is_some_and(same) {
            // Only neighbours: Wi-Fi before airplane mode isn't Wi-Fi after it.
            out.pop();
        }
        out.push(a);
    }
    out
}

/// While the tab is open, state is re-read this often so changes made
/// elsewhere (the keyboard, Windows quick settings) show up.
const REFRESH_MS: u64 = 2000;
/// How often, and how far apart, a Wi-Fi list that fails is asked again.
const WIFI_TRIES: u32 = 6;
const WIFI_RETRY_MS: u64 = 1000;
/// While Windows is still busy with a list.
const WAITING_MS: u64 = 250;
/// Windows usually has a list at once.
const LIST_MS: u64 = 100;
/// After this long without a list, the page says so (ms).
const SLOW_MS: u64 = 6000;
/// How long Windows may take to switch something, and how often to look.
const SWITCH_MS: u64 = 3000;
const LOOK_MS: u64 = 100;
/// An open Wi-Fi list rescans this often (a scan takes a few seconds).
const RESCAN_SECS: u64 = 10;

pub struct Service {
    cmd: Sender<ControlAction>,
    sent: Cell<u64>,
}

impl Service {
    pub fn start(tx: EventSender) -> Service {
        let (cmd, rx) = channel();
        let spawned = std::thread::Builder::new().name("controls".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            run(&tx, &rx);
        });
        if let Err(e) = spawned {
            log::debug(&format!("controls thread failed to start: {e}"));
        }
        Service { cmd, sent: Cell::new(0) }
    }

    pub fn act(&self, a: ControlAction) {
        if self.cmd.send(a).is_ok() {
            self.sent.set(self.sent.get() + 1);
        }
    }

    /// `s` is from before the last click: a newer one is on its way.
    pub fn is_old(&self, s: &ControlsState) -> bool {
        s.answered < self.sent.get()
    }
}

struct Devices {
    audio: Option<Audio>,
    display: Display,
    radios: Radios,
    procs: ProcReader,
    brightness: Option<f32>,
    detail: Option<DetailKind>,
    wifi: Option<Arc<Wifi>>,
    /// The list Windows was asked for.
    asked: Option<(DetailKind, Receiver<List>)>,
    /// When it was asked.
    asked_at: Option<Instant>,
    last_scan: Option<Instant>,
    networks: Vec<WifiNet>,
    bt: Vec<BtDevice>,
    access: AccessState,
    project: Option<ProjectMode>,
    cast: Vec<String>,
    list_ready: bool,
    list_slow: bool,
    /// Why the open page's list couldn't be read (e.g. location is off).
    list_error: Option<String>,
    /// The connected device's battery as last found (its address, the
    /// battery), filled in by a thread of its own, and when it was asked.
    bt_battery: Arc<std::sync::Mutex<Option<(String, Option<u8>)>>>,
    bt_asked: Option<(String, Instant)>,
    /// A battery search is on its way: no second one on top of it.
    bt_busy: Arc<std::sync::atomic::AtomicBool>,
    /// Pages whose list Windows has given once: opened again, it shows at
    /// once while Windows is asked again (after Bluetooth is turned on that
    /// takes up to half a minute).
    known: Vec<DetailKind>,
}

/// What a page shows, as Windows gave it.
enum List {
    Wifi(Result<Vec<WifiNet>, String>),
    Bluetooth(Vec<BtDevice>),
    Cast(Vec<String>),
}

impl List {
    fn kind(&self) -> DetailKind {
        match self {
            List::Wifi(_) => DetailKind::Wifi,
            List::Bluetooth(_) => DetailKind::Bluetooth,
            List::Cast(_) => DetailKind::Cast,
        }
    }

    fn len(&self) -> usize {
        match self {
            List::Wifi(l) => l.as_ref().map_or(0, Vec::len),
            List::Bluetooth(l) => l.len(),
            List::Cast(l) => l.len(),
        }
    }
}

#[cfg(test)]
mod tests;
