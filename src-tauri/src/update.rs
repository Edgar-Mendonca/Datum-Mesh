//! Updates from GitHub Releases: compare versions, download the installer, check its
//! SHA-256 against SHA256SUMS.txt, then run it silently and restart.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use tauri::{AppHandle, Emitter};

const REPO: &str = "Edgar-Mendonca/Datum-Mesh";

#[derive(Serialize)]
pub struct Info {
    current: &'static str,
    latest: Option<String>,
    beta: bool,
    available: bool,
    notes: String,
    published: String,
    url: Option<String>,
    sums: Option<String>,
    size: u64,
    page: String,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(30))
        .try_proxy_from_env(true)
        .user_agent(concat!("DatumMesh/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// 0.3.0-beta.2 → [0, 3, 0, 0, 2]; 0.3.0 → [0, 3, 0, 1, 0], so a release beats its betas.
fn parts(v: &str) -> Vec<u64> {
    let v = v.trim_start_matches('v');
    let (main, pre) = v.split_once('-').unwrap_or((v, ""));
    let mut out: Vec<u64> = main.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    out.resize(3, 0);
    out.push(pre.is_empty() as u64);
    out.push(pre.rsplit('.').next().and_then(|n| n.parse().ok()).unwrap_or(0));
    out
}

/// The newest release; with `beta`, pre-releases count too.
pub fn check(beta: bool) -> Result<Info, String> {
    let current = env!("CARGO_PKG_VERSION");
    let page = format!("https://github.com/{REPO}/releases");
    let none = |page| Info { current, latest: None, beta: false, available: false, notes: String::new(), published: String::new(), url: None, sums: None, size: 0, page };
    let url = if beta { format!("https://api.github.com/repos/{REPO}/releases?per_page=10") } else { format!("https://api.github.com/repos/{REPO}/releases/latest") };
    let rel: serde_json::Value = match agent().get(&url).call() {
        Ok(r) => {
            let v: serde_json::Value = r.into_json().map_err(|e| e.to_string())?;
            match v.as_array() {
                Some(list) => match list.iter().filter(|r| !r["draft"].as_bool().unwrap_or(false)).max_by(|a, b| parts(a["tag_name"].as_str().unwrap_or("")).cmp(&parts(b["tag_name"].as_str().unwrap_or("")))) {
                    Some(r) => r.clone(),
                    None => return Ok(none(page)),
                },
                None => v,
            }
        }
        Err(ureq::Error::Status(404, _)) => return Ok(none(page)),
        Err(ureq::Error::Status(c, _)) => return Err(format!("GitHub answered {c}. Try again later.")),
        Err(_) => return Err("Could not reach GitHub. Check your internet connection.".into()),
    };
    let latest = rel["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    let assets = rel["assets"].as_array().cloned().unwrap_or_default();
    let find = |suffix: &str| assets.iter().find(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(suffix)));
    let exe = find("-setup.exe");
    Ok(Info {
        current,
        available: !latest.is_empty() && parts(&latest) > parts(current),
        latest: Some(latest),
        beta: rel["prerelease"].as_bool().unwrap_or(false),
        notes: rel["body"].as_str().unwrap_or("").into(),
        published: rel["published_at"].as_str().unwrap_or("").get(..10).unwrap_or("").into(),
        url: exe.and_then(|a| a["browser_download_url"].as_str()).map(Into::into),
        sums: find("sha256sums.txt").and_then(|a| a["browser_download_url"].as_str()).map(Into::into),
        size: exe.and_then(|a| a["size"].as_u64()).unwrap_or(0),
        page: rel["html_url"].as_str().map(Into::into).unwrap_or(page),
    })
}

pub fn install(app: &AppHandle, url: &str, sums: Option<&str>) -> Result<(), String> {
    let base = format!("https://github.com/{REPO}/releases/download/");
    if !url.starts_with(&base) || sums.is_some_and(|s| !s.starts_with(&base)) {
        return Err("Updates are only installed from the Datum Mesh releases page.".into());
    }
    // 0.11.3 (audit DM-14): a release without its checksums is not installed (it was, unchecked).
    let sums = need_sums(sums)?;
    if !cfg!(windows) {
        return Err("Automatic install is for Windows. Download the new version from the releases page.".into());
    }
    let name = url.rsplit('/').next().unwrap_or("DatumMesh-setup.exe").to_string();
    let dest = std::env::temp_dir().join(&name);
    let resp = agent().get(url).call().map_err(|e| format!("Download failed: {e}"))?;
    let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let (mut src, mut file) = (resp.into_reader(), std::fs::File::create(&dest).map_err(|e| e.to_string())?);
    let (mut hash, mut buf, mut done, mut last) = (Sha256::new(), vec![0u8; 1 << 16], 0u64, 0u64);
    loop {
        let n = src.read(&mut buf).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hash.update(&buf[..n]);
        done += n as u64;
        if total > 0 && done * 100 / total > last {
            last = done * 100 / total;
            let _ = app.emit("update-progress", last);
        }
    }
    drop(file);
    let fail = |e: String| format!("Could not fetch checksums: {e}");
    let list = agent().get(sums).call().map_err(|e| fail(e.to_string()))?.into_string().map_err(|e| fail(e.to_string()))?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !matches_sums(&list, &name, &got) {
        let _ = std::fs::remove_file(&dest);
        return Err("The download did not match its checksum and was deleted. Try again.".into());
    }
    let _ = app.emit("update-progress", 100u64);
    launch(&dest)?;
    app.exit(0);
    Ok(())
}

/// The checksums' address, or why there is nothing to install without them.
fn need_sums(sums: Option<&str>) -> Result<&str, String> {
    sums.filter(|s| !s.is_empty()).ok_or_else(|| "This release has no checksums (SHA256SUMS.txt), so it cannot be checked and is not installed. Download it from the releases page.".into())
}

/// Whether the checksums list gives this file exactly this SHA-256 (a missing line never does).
fn matches_sums(list: &str, name: &str, got: &str) -> bool {
    list.lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        Some((w.next()?, w.next()?.trim_start_matches('*')))
    }).any(|(h, f)| f == name && !got.is_empty() && h.eq_ignore_ascii_case(got))
}

/// Waits for this process to exit, installs silently, then starts the new version.
#[cfg(windows)]
fn launch(installer: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let line = format!(
        "/C ping -n 3 127.0.0.1 >nul & start \"\" /wait \"{}\" /S & start \"\" \"{}\"",
        installer.display(),
        exe.display()
    );
    std::process::Command::new("cmd")
        .raw_arg(line)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|e| format!("Could not start the installer: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn launch(_: &std::path::Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.11.3 (audit DM-14): no checksums, no install; a list without the file, or with another
    /// hash, never passes.
    #[test]
    fn an_update_without_a_matching_checksum_is_not_installed() {
        assert!(need_sums(None).unwrap_err().contains("no checksums"));
        assert!(need_sums(Some("")).is_err());
        assert_eq!(need_sums(Some("https://x/SHA256SUMS.txt")), Ok("https://x/SHA256SUMS.txt"));
        let h = "ab".repeat(32);
        let list = format!("{h}  DatumMesh-0.11.3-setup.exe\n{}  other.exe\n", "cd".repeat(32));
        assert!(matches_sums(&list, "DatumMesh-0.11.3-setup.exe", &h));
        assert!(matches_sums(&list, "DatumMesh-0.11.3-setup.exe", &h.to_uppercase()));
        assert!(!matches_sums(&list, "DatumMesh-0.11.3-setup.exe", &"cd".repeat(32)));
        assert!(!matches_sums(&list, "DatumMesh-0.11.2-setup.exe", &h), "a file the list does not name");
        assert!(!matches_sums(&format!("{h}  xDatumMesh-0.11.3-setup.exe"), "DatumMesh-0.11.3-setup.exe", &h), "the name in full, not its end");
        assert!(!matches_sums("", "DatumMesh-0.11.3-setup.exe", &h));
    }
}
