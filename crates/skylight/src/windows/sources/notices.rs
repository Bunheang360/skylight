//! The system only sends change events to packaged apps, so this looks every
//! couple of seconds, and only while at least one app is picked.

use super::{picked, Notice, Notices};
use crate::sources::media::decode;
use crate::sources::{post, Event};
use std::collections::HashSet;
use std::time::Duration;
use windows::core::Result;
use windows::Foundation::Size;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::UI::Notifications::Management::UserNotificationListener;
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

const LOOK: Duration = Duration::from_secs(2);
/// With no app picked, only refresh the list offered in the menu.
const REST: Duration = Duration::from_secs(300);

impl Notices {
    /// `side` is the icon size to decode, in pixels.
    pub fn start(allowed: Vec<String>, side: u32) -> Self {
        let me = Self::default();
        me.allow(allowed);
        let shared = me.clone();
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let _ = watch(&shared, side);
        });
        me
    }
}

fn watch(shared: &Notices, side: u32) -> Result<()> {
    let listener = UserNotificationListener::Current()?;
    // Everything already waiting at the start is old news.
    let mut seen: Option<HashSet<u32>> = None;
    loop {
        if let Ok(all) = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()) {
            let mut now = HashSet::new();
            for n in &all {
                let Ok(id) = n.Id() else { continue };
                now.insert(id);
                if seen.as_ref().is_some_and(|s| s.contains(&id)) {
                    continue;
                }
                let Ok(app) = name(&n) else { continue };
                let wanted = {
                    let mut s = shared.0 .0.lock().unwrap();
                    if !s.apps.contains(&app) {
                        s.apps.push(app.clone());
                    }
                    picked(&s.allowed, &app)
                };
                if wanted && seen.is_some() {
                    if let Ok(notice) = read(&n, app, side) {
                        post(Event::Notice(Box::new(notice)));
                    }
                }
            }
            seen = Some(now);
        }
        let (lock, wake) = &*shared.0;
        let s = lock.lock().unwrap();
        let wait = if s.allowed.is_empty() { REST } else { LOOK };
        let (s, rest) = wake.wait_timeout(s, wait).unwrap();
        let was_resting = wait == REST && !rest.timed_out();
        drop(s);
        if was_resting {
            // Just switched on: skip what arrived while nobody was looking.
            seen = None;
        }
    }
}

fn name(n: &UserNotification) -> Result<String> {
    Ok(n.AppInfo()?.DisplayInfo()?.DisplayName()?.to_string_lossy())
}

fn read(n: &UserNotification, app: String, side: u32) -> Result<Notice> {
    let info = n.AppInfo()?;
    let texts = n
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?
        .GetTextElements()?;
    let mut lines = vec![];
    for t in &texts {
        let line = t.Text()?.to_string_lossy();
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            lines.push(line);
        }
    }
    let title = if lines.is_empty() { app } else { lines.remove(0) };
    let size = Size { Width: side as f32, Height: side as f32 };
    let icon = info.DisplayInfo()?.GetLogo(size).and_then(|l| decode(&l.into(), side)).ok();
    let id = info.AppUserModelId()?.to_string_lossy();
    Ok(Notice { id, title, body: lines.join(" \u{b7} "), icon })
}
