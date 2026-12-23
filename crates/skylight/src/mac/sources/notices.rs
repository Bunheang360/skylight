//! macOS lets no app read the notifications of others, so nothing arrives. The
//! list of picked apps is kept for settings shared with Windows.

use super::Notices;

impl Notices {
    pub fn start(allowed: Vec<String>, _: u32) -> Self {
        let notices = Self::default();
        notices.allow(allowed);
        notices
    }
}
