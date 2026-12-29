use serde_json::Value;
use std::time::Duration;

// The manual release check and printer API use separate requests. Never forward
// the printer token to a redirect, or include the URL or headers in UI errors.
pub fn json(url: &str, token: Option<&str>) -> Option<Value> {
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();
    let mut request = agent
        .get(url)
        .header("User-Agent", concat!("UMS/", env!("CARGO_PKG_VERSION")));
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = request.call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let data = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    serde_json::from_slice(&data).ok()
}
