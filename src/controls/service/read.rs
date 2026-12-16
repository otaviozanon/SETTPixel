//! Reading the whole control state and retrying lists while Windows settles.

use super::*;

pub(super) fn read(d: &mut Devices, answered: u64, error: Option<String>) -> ControlsState {
    let (wifi, bluetooth) = d.radios.states();
    ControlsState {
        volume: d.audio.as_ref().and_then(|a| a.volume()),
        outputs: d.audio.as_ref().map(|a| a.list_outputs()).unwrap_or_default(),
        apps: d.audio.as_ref().map(|a| a.apps()).unwrap_or_default(),
        mic_muted: d.audio.as_ref().and_then(|a| a.mic_muted()),
        brightness: d.brightness,
        screen: d.display.chosen(),
        screens: d.display.screens().len(),
        wifi,
        wifi_name: wifi.filter(|on| *on).and_then(|_| network::wifi_name()),
        bluetooth,
        bt_connected: bluetooth.filter(|on| *on).and_then(|_| d.connected_device()),
        airplane: radios::airplane(),
        energy_saver: system::energy_saver(),
        live_captions: system::live_captions(&mut d.procs),
        night_light: nightlight::read(),
        hotspot: network::hotspot(),
        nearby: system::nearby(),
        battery: system::battery(),
        networks: d.networks.clone(),
        bt_devices: d.bt.clone(),
        access: d.access.clone(),
        project: d.project,
        cast_targets: d.cast.clone(),
        list_ready: d.list_ready,
        list_slow: d.list_slow,
        answered,
        error: error.or_else(|| list_error_shown(d.list_error.clone(), wifi)),
    }
}

/// Reads with `read` until it works, at most `tries` times `wait` apart:
/// just after Wi-Fi is turned on Windows can't list networks for a moment.
/// Location being off is no such moment.
pub(super) fn read_again<T>(mut read: impl FnMut() -> Result<T, String>, tries: u32, wait: Duration) -> Result<T, String> {
    let mut got = read();
    for _ in 1..tries {
        match &got {
            Err(e) if e != LOCATION_OFF => std::thread::sleep(wait),
            _ => break,
        }
        got = read();
    }
    got
}

/// The Wi-Fi list's error, unless Wi-Fi is off: then Windows can't list
/// networks, and the page already says the radio is off.
pub(super) fn list_error_shown(err: Option<String>, wifi: Option<bool>) -> Option<String> {
    err.filter(|_| wifi != Some(false))
}

