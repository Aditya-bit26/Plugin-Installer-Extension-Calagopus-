use crate::models::VerifiedJar;
use anyhow::anyhow;
use axum::http::StatusCode;
use futures_util::StreamExt;
use reqwest::Url;
use sha1::{Digest as _, Sha1};
use sha2::{Sha256, Sha512};
use shared::response::DisplayError;
use std::net::{IpAddr, SocketAddr};

const DEFAULT_ALLOWED_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "api.modrinth.com",
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
    "media.forgecdn.net",
    "cdn.curseforge.com",
    "hangarcdn.papermc.io",
    "hangar.papermc.io",
    "api.spiget.org",
    "www.spigotmc.org",
    "spigotmc.org",
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "codeload.github.com",
];

pub fn http_err(status: StatusCode, msg: impl Into<String>) -> anyhow::Error {
    DisplayError::new(msg.into()).with_status(status).into()
}

pub fn sanitize_plugin_filename(raw: &str) -> Result<String, anyhow::Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(http_err(
            StatusCode::BAD_REQUEST,
            "Plugin filename cannot be empty.",
        ));
    }

    let base = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .trim();

    if base.is_empty() || base == "." || base == ".." || base.contains('\0') {
        return Err(http_err(
            StatusCode::BAD_REQUEST,
            "Invalid plugin filename.",
        ));
    }

    let mut clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();

    if clean.len() > 200 {
        clean.truncate(200);
    }

    let lower = clean.to_ascii_lowercase();
    if !lower.ends_with(".jar") && !lower.ends_with(".jar.disabled") {
        clean.push_str(".jar");
    }

    if clean.starts_with('.') || clean.contains("..") {
        return Err(http_err(
            StatusCode::BAD_REQUEST,
            "Invalid plugin filename.",
        ));
    }

    Ok(clean)
}

/// Validates a name that already exists on disk without rewriting it.
pub fn validate_existing_filename(raw: &str) -> Result<String, anyhow::Error> {
    let lower = raw.to_ascii_lowercase();
    if raw.len() > 255
        || raw.starts_with('.')
        || raw.contains(['/', '\\', '\0'])
        || !(lower.ends_with(".jar") || lower.ends_with(".jar.disabled"))
    {
        return Err(http_err(StatusCode::BAD_REQUEST, "Invalid plugin filename."));
    }
    Ok(raw.to_string())
}

pub fn sanitize_config_folder_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            a == 0
                || a >= 224
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b == 18 || b == 19))
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            // only global unicast (2000::/3), minus 6to4 and Teredo which embed IPv4
            (s[0] & 0xe000) != 0x2000 || s[0] == 0x2002 || (s[0] == 0x2001 && s[1] == 0)
        }
    }
}

/// Resolves the host, rejects non-public addresses and pins the client to the checked ones.
async fn pinned_client(url: &Url) -> Result<reqwest::Client, anyhow::Error> {
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| http_err(StatusCode::BAD_GATEWAY, "Could not resolve download host."))?
        .collect();

    if addrs.is_empty() || addrs.iter().any(|a| is_forbidden_ip(a.ip())) {
        return Err(http_err(
            StatusCode::FORBIDDEN,
            "Download host resolves to a blocked address.",
        ));
    }

    client_builder()
        .no_proxy()
        .resolve_to_addrs(host, &addrs)
        .build()
        .map_err(|e| anyhow!("Failed to initialize HTTP client: {e}"))
}

fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent("calagopus-plugin-installer/1.0.0 (adi; https://calagopus.com)")
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(60))
}

pub fn validate_download_url(
    raw_url: &str,
    extra_hosts: &[compact_str::CompactString],
    allow_any_https: bool,
) -> Result<Url, anyhow::Error> {
    let url = Url::parse(raw_url.trim())
        .map_err(|_| http_err(StatusCode::BAD_REQUEST, "Invalid download URL."))?;

    if url.scheme() != "https" {
        return Err(http_err(
            StatusCode::BAD_REQUEST,
            "Only HTTPS download URLs are allowed.",
        ));
    }

    let host = url
        .host_str()
        .ok_or_else(|| http_err(StatusCode::BAD_REQUEST, "Download URL is missing a host."))?
        .to_ascii_lowercase();

    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err(http_err(
            StatusCode::FORBIDDEN,
            "Downloads from local or internal hosts are blocked.",
        ));
    }

    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
        && is_forbidden_ip(ip)
    {
        return Err(http_err(
            StatusCode::FORBIDDEN,
            "Downloads from private or loopback IP addresses are blocked.",
        ));
    }

    if allow_any_https {
        return Ok(url);
    }

    let matches_default = DEFAULT_ALLOWED_HOSTS.iter().any(|allowed| *allowed == host);
    let matches_extra = extra_hosts.iter().any(|raw| {
        let allowed = raw.trim().to_ascii_lowercase();
        !allowed.is_empty()
            && (host == allowed
                || allowed
                    .strip_prefix("*.")
                    .is_some_and(|suffix| host.ends_with(&format!(".{suffix}"))))
    });

    if !matches_default && !matches_extra {
        return Err(http_err(
            StatusCode::FORBIDDEN,
            format!("Download host '{host}' is not on the plugin installer allowlist."),
        ));
    }

    Ok(url)
}

pub fn build_http_client() -> Result<reqwest::Client, anyhow::Error> {
    client_builder()
        .build()
        .map_err(|e| anyhow!("Failed to initialize HTTP client: {e}"))
}

pub async fn download_verified_jar(
    initial_url: &str,
    extra_hosts: &[compact_str::CompactString],
    allow_any_https: bool,
    max_bytes: usize,
) -> Result<VerifiedJar, anyhow::Error> {
    let mut current_url = validate_download_url(initial_url, extra_hosts, allow_any_https)?;
    let max_redirects = 5;

    let mut response = None;
    for _ in 0..=max_redirects {
        let client = pinned_client(&current_url).await?;
        let resp = client.get(current_url.clone()).send().await.map_err(|e| {
            http_err(
                StatusCode::BAD_GATEWAY,
                format!("Failed to download plugin: {e}"),
            )
        })?;

        if resp.status().is_redirection() {
            let location = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    http_err(StatusCode::BAD_GATEWAY, "Redirect missing Location header.")
                })?;

            let next = current_url
                .join(location)
                .map_err(|_| http_err(StatusCode::BAD_GATEWAY, "Invalid redirect URL."))?;

            current_url = validate_download_url(next.as_str(), extra_hosts, allow_any_https)?;
            continue;
        }

        if !resp.status().is_success() {
            return Err(http_err(
                StatusCode::BAD_GATEWAY,
                format!("Upstream returned HTTP {} while downloading plugin.", resp.status()),
            ));
        }

        response = Some(resp);
        break;
    }

    let resp = response.ok_or_else(|| {
        http_err(
            StatusCode::BAD_GATEWAY,
            "Too many redirects while downloading plugin.",
        )
    })?;

    if let Some(len) = resp.content_length()
        && len as usize > max_bytes
    {
        return Err(http_err(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!(
                "Plugin file ({:.1} MB) exceeds the configured limit ({:.1} MB).",
                len as f64 / (1024.0 * 1024.0),
                max_bytes as f64 / (1024.0 * 1024.0)
            ),
        ));
    }

    let mut bytes = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| {
            http_err(
                StatusCode::BAD_GATEWAY,
                format!("Error reading plugin stream: {e}"),
            )
        })?;

        if bytes.len() + chunk.len() > max_bytes {
            return Err(http_err(
                StatusCode::PAYLOAD_TOO_LARGE,
                format!(
                    "Plugin file exceeds the configured limit ({:.1} MB).",
                    max_bytes as f64 / (1024.0 * 1024.0)
                ),
            ));
        }

        bytes.extend_from_slice(&chunk);
    }

    if bytes.len() < 4 || &bytes[0..2] != b"PK" {
        return Err(http_err(
            StatusCode::BAD_REQUEST,
            "Downloaded file is not a valid JAR/ZIP archive (likely blocked or an HTML error page).",
        ));
    }

    let mut sha1_hasher = Sha1::new();
    sha1_hasher.update(&bytes);
    let sha1 = hex::encode(sha1_hasher.finalize());

    let mut sha256_hasher = Sha256::new();
    sha256_hasher.update(&bytes);
    let sha256 = hex::encode(sha256_hasher.finalize());

    let mut sha512_hasher = Sha512::new();
    sha512_hasher.update(&bytes);
    let sha512 = hex::encode(sha512_hasher.finalize());

    let curseforge_fingerprint = compute_curseforge_fingerprint(&bytes);

    Ok(VerifiedJar {
        bytes,
        sha1,
        sha256,
        sha512,
        curseforge_fingerprint,
    })
}

/// CurseForge MurmurHash2 (seed=1) fingerprint after stripping ASCII whitespace bytes (9, 10, 13, 32).
pub fn compute_curseforge_fingerprint(data: &[u8]) -> u32 {
    const M: u32 = 0x5bd1_e995;
    const R: u32 = 24;

    let significant = || {
        data.iter()
            .copied()
            .filter(|b| !matches!(b, 9 | 10 | 13 | 32))
    };

    let mut h: u32 = 1 ^ (significant().count() as u32);
    let mut block = [0u8; 4];
    let mut len = 0;
    for byte in significant() {
        block[len] = byte;
        len += 1;
        if len == 4 {
            let mut k = u32::from_le_bytes(block);
            k = k.wrapping_mul(M);
            k ^= k >> R;
            k = k.wrapping_mul(M);
            h = h.wrapping_mul(M);
            h ^= k;
            len = 0;
        }
    }

    if len > 0 {
        for (i, byte) in block[..len].iter().enumerate() {
            h ^= (*byte as u32) << (8 * i);
        }
        h = h.wrapping_mul(M);
    }

    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h
}

pub fn normalize_plugin_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_non_public_addresses() {
        for ip in [
            "127.0.0.1", "10.0.0.1", "172.16.0.1", "192.168.1.1", "169.254.169.254",
            "100.64.0.1", "0.0.0.0", "224.0.0.1", "::1", "::ffff:127.0.0.1",
            "fe80::1", "fc00::1", "64:ff9b::7f00:1", "2002:7f00:1::",
        ] {
            assert!(is_forbidden_ip(ip.parse().unwrap()), "{ip} allowed");
        }
        for ip in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(!is_forbidden_ip(ip.parse().unwrap()), "{ip} blocked");
        }
    }

    #[test]
    fn existing_filenames_are_kept_as_is() {
        for ok in ["Plugin (1).jar", "[1.20]Essentials.jar", "a.jar.disabled"] {
            assert_eq!(validate_existing_filename(ok).unwrap(), ok);
        }
        for bad in ["../a.jar", "a/b.jar", ".pi-tmp.jar", "config.yml", ""] {
            assert!(validate_existing_filename(bad).is_err(), "{bad} accepted");
        }
    }

    #[test]
    fn fingerprint_ignores_whitespace() {
        assert_eq!(
            compute_curseforge_fingerprint(b"ab c\td\r\nefg"),
            compute_curseforge_fingerprint(b"abcdefg")
        );
    }
}
