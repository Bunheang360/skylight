//! Requests with `ureq`.

use std::time::Duration;
use windows::core::{Error, Result};

/// Real answers are a few KB, pictures a few more; stop anything absurd.
const MOST: u64 = 4 << 20;

pub(super) fn ask(host: &str, path: &str, form: Option<String>) -> Result<Vec<u8>> {
    request(&format!("https://{host}{path}"), form)
}

/// A whole address, for artwork that players keep online.
pub fn request(url: &str, form: Option<String>) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("island-client/1.0")
        // What the service says when it refuses a sign-in is wanted.
        .http_status_as_error(form.is_none())
        .build()
        .into();
    let answer = match form {
        Some(form) => agent.post(url).content_type("application/x-www-form-urlencoded").send(form),
        None => agent.get(url).call(),
    };
    let mut answer = answer.map_err(Error::new)?;
    answer.body_mut().with_config().limit(MOST).read_to_vec().map_err(Error::new)
}
