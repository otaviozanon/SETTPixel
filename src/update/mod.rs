//! Updates from the project's releases on GitHub: looked for every ten
//! minutes, fetched, and put in place when the user says so. The fetched file
//! is the release's own SETTPixel.exe, checked against the API's size and
//! executable header before it is kept.

pub mod offer;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use crate::i18n::tr;
use crate::config::data_dir;
use crate::setup::install;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::{self, Net};
use offer::{Found, Offer};

pub const PAGE: &str = "https://github.com/otaviozanon/SETTPixel";
/// Where people can support the project with a coffee or a monthly amount.
pub const SPONSOR: &str = "https://github.com/otaviozanon";
const API: &str = "https://api.github.com/repos/otaviozanon/SETTPixel/releases/latest";
const ASSET: &str = "SETTPixel.exe";
const EVERY: Duration = Duration::from_secs(10 * 60);
/// After signing in, the network takes a moment.
const FIRST: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Unknown,
    Looking,
    Latest,
    /// Fetched; it can be put in place.
    Ready(Offer),
    Trouble,
}

thread_local! {
    /// The looking thread, and whether it looks by itself.
    static THREAD: RefCell<Option<(bool, Sender<()>)>> = const { RefCell::new(None) };
    static TO_APP: RefCell<Option<EventSender>> = const { RefCell::new(None) };
    static STATUS: RefCell<Status> = const { RefCell::new(Status::Unknown) };
}

fn folder() -> PathBuf {
    data_dir().join("update")
}

/// UI thread: starts looking, or only when asked to (`by_itself` off).
pub fn sync(by_itself: bool, tx: &EventSender) {
    TO_APP.set(Some(tx.clone()));
    THREAD.with_borrow_mut(|t| {
        if t.as_ref().is_some_and(|(b, _)| *b == by_itself) {
            return;
        }
        let (ask, asked) = channel();
        let tx = tx.clone();
        net::spawn("update", move || run(&tx, &asked, by_itself));
        // The one before ends as its sender goes.
        *t = Some((by_itself, ask));
    });
}

/// Where things stand, for the Settings window.
pub fn status() -> Status {
    STATUS.with_borrow(Clone::clone)
}

/// The user wants to know now.
pub fn check_now() {
    let sent = THREAD.with_borrow(|t| t.as_ref().is_some_and(|(_, ask)| ask.send(()).is_ok()));
    if sent && !matches!(status(), Status::Ready(_)) {
        STATUS.set(Status::Looking);
    }
}

/// From the Settings window: the app is to do it.
pub fn ask_install() {
    TO_APP.with_borrow(|t| {
        if let Some(tx) = t {
            tx.send(AppEvent::InstallUpdate);
        }
    });
}

/// News from the thread. True: an update has just become ready.
pub fn note(now: Status) -> bool {
    let was = STATUS.replace(now.clone());
    matches!(now, Status::Ready(_)) && was != now
}

/// What to say after looking: a fetched update stays there without a network.
fn after(found: Option<Status>, ready: &Option<Offer>) -> Status {
    match (found, ready) {
        (Some(s @ Status::Ready(_)), _) => s,
        (_, Some(o)) => Status::Ready(o.clone()),
        (Some(s), None) => s,
        (None, None) => Status::Trouble,
    }
}

fn run(tx: &EventSender, asked: &Receiver<()>, by_itself: bool) {
    let mut ready: Option<Offer> = None;
    let mut wait = FIRST;
    loop {
        let next = if by_itself { asked.recv_timeout(wait) } else { asked.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        if next == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        wait = EVERY;
        let found = look(&ready).inspect_err(|e| log::debug(&format!("update: {e}"))).ok();
        let now = after(found, &ready);
        if let Status::Ready(o) = &now {
            ready = Some(o.clone());
        }
        tx.send(AppEvent::Update(now));
    }
}

/// The release executable that lies there, if it is still the one of `offer`.
fn fetched(offer: &Offer) -> Option<Vec<u8>> {
    std::fs::read(folder().join(ASSET)).ok().filter(|f| offer.matches(f))
}

/// Looks at the newest release, and fetches its SETTPixel.exe if it is newer.
fn look(ready: &Option<Offer>) -> Result<Status, String> {
    let net = Net::new().map_err(|e| e.to_string())?;
    let json = net.json(API).map_err(|e| e.to_string())?.ok_or("no release to be found")?;
    let offer = match offer::read(json, offer::current()) {
        Found::Latest => return Ok(Status::Latest),
        Found::Refused => return Err("the newest release has no SETTPixel.exe".into()),
        Found::Newer(o) => o,
    };
    if ready.as_ref() == Some(&offer) && fetched(&offer).is_some() {
        return Ok(Status::Ready(offer));
    }
    let file = net.bytes(&offer.url).map_err(|e| e.to_string())?.ok_or("the release has no SETTPixel.exe")?;
    if !offer.matches(&file) {
        return Err("the download isn't the release's SETTPixel.exe".into());
    }
    std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(folder().join(ASSET), file)).map_err(|e| e.to_string())?;
    Ok(Status::Ready(offer))
}

/// Starts the fetched release; it waits for this program to end, takes its
/// place and starts it again.
pub fn install() -> Result<(), String> {
    let Status::Ready(offer) = status() else { return Err(tr("There is no update").into()) };
    // Once more: it has been lying there.
    let Some(file) = fetched(&offer) else {
        check_now();
        return Err(tr("The update is being fetched again").into());
    };
    // Outside our folder, which it works on.
    let next = std::env::temp_dir().join(ASSET);
    std::fs::write(&next, file).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no folder")?;
    let from = folder().join("from.txt");
    let _ = std::fs::write(&from, env!("CARGO_PKG_VERSION"));
    install::start_setup(&next, crate::setup::UPDATE, dir).inspect_err(|_| {
        // Nothing was tried, so the next start has nothing to report.
        let _ = std::fs::remove_file(&from);
    })
}

#[derive(Debug, PartialEq)]
pub enum Finished {
    /// This is the new version.
    New,
    /// The old one had to be started again.
    Not,
}

fn how_it_went(from: &str) -> Finished {
    if from.trim() == env!("CARGO_PKG_VERSION") { Finished::Not } else { Finished::New }
}

/// At the start: tidies up after an update; None: there was none.
pub fn finish() -> Option<Finished> {
    if let Some(app) = data_dir().parent() {
        install::tidy(app);
    }
    let dir = folder();
    let from = std::fs::read_to_string(dir.join("from.txt")).ok()?;
    net::spawn("update-tidy", move || {
        // The copy of the new version that started us is about to end.
        for _ in 0..20 {
            let next = std::env::temp_dir().join(ASSET);
            if (!next.exists() || std::fs::remove_file(&next).is_ok()) && std::fs::remove_dir_all(&dir).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        log::debug("update: its folder is still in use");
    });
    Some(how_it_went(&from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        let json = serde_json::from_str(offer::RELEASE).unwrap();
        let Found::Newer(o) = offer::read(json, [0, 0, 0]) else { panic!() };
        o
    }

    #[test]
    fn a_fetched_update_stays_without_a_network() {
        let o = offer();
        assert_eq!(after(None, &None), Status::Trouble);
        assert_eq!(after(None, &Some(o.clone())), Status::Ready(o.clone()));
        assert_eq!(after(Some(Status::Latest), &None), Status::Latest);
        assert_eq!(after(Some(Status::Ready(o.clone())), &None), Status::Ready(o));
    }

    #[test]
    fn the_same_version_again_means_it_didnt_work() {
        assert_eq!(how_it_went(concat!(env!("CARGO_PKG_VERSION"), "\r\n")), Finished::Not);
        assert_eq!(how_it_went("0.0.1"), Finished::New);
    }

    #[test]
    fn an_update_is_news_once() {
        let o = offer();
        assert!(!note(Status::Latest));
        assert!(note(Status::Ready(o.clone())));
        assert!(!note(Status::Ready(o)));
    }
}
