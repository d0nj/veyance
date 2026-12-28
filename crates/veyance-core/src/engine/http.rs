use std::time::Duration;

use reqwest::{Client, Proxy};

use crate::model::{ProxyConfig, ProxyMode};

pub(super) fn build_http_client(
    user_agent: &str,
    proxy_cfg: &ProxyConfig,
) -> (Client, Option<String>) {
    let mut warning: Option<String> = None;

    let safe_ua = if reqwest::header::HeaderValue::from_str(user_agent.trim()).is_ok()
        && !user_agent.trim().is_empty()
    {
        user_agent.trim()
    } else {
        warning = Some(String::from(
            "Invalid User-Agent header value; using default Veyance/0.1",
        ));
        "Veyance/0.1"
    };

    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        let scheme = attempt.url().scheme();
        if scheme != "http" && scheme != "https" {
            return attempt.error("unsupported redirect scheme");
        }
        if let Some(prev) = attempt.previous().last()
            && prev.scheme() == "https"
            && scheme == "http"
        {
            return attempt.error("refusing https to http redirect downgrade");
        }
        attempt.follow()
    });

    let mut builder = Client::builder()
        .user_agent(safe_ua)
        .pool_max_idle_per_host(16)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .tcp_nodelay(true)
        .redirect(redirect_policy);

    match proxy_cfg.mode {
        ProxyMode::System => {}
        ProxyMode::Direct => {
            builder = builder.no_proxy();
        }
        ProxyMode::Manual => {
            let trimmed = proxy_cfg.url.trim();
            if !trimmed.is_empty() {
                match Proxy::all(trimmed) {
                    Ok(mut p) => {
                        if let Some(ref user) = proxy_cfg.username
                            && !user.is_empty()
                        {
                            let pass = proxy_cfg.password.as_deref().unwrap_or("");
                            p = p.basic_auth(user, pass);
                        }
                        builder = builder.proxy(p);
                    }
                    Err(e) => {
                        warning = Some(format!("Invalid proxy URL ({trimmed}): {e}"));
                    }
                }
            }
        }
    }

    let client = builder.build().unwrap_or_else(|e| {
        warning = Some(format!("HTTP client build warning: {e}"));
        Client::builder()
            .user_agent("Veyance/0.1")
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new())
    });

    (client, warning)
}
