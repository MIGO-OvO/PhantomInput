use std::os::windows::process::CommandExt;
use std::path::PathBuf;

use futures_util::StreamExt;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

pub const GITHUB_REPO: &str = "MIGO-OvO/PhantomInput";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub sha256_url: Option<String>,
    pub published_at: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgressEvent {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: u8,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    published_at: Option<String>,
    body: Option<String>,
    assets: Vec<GhAsset>,
}

fn parse_release_from_json(raw: &str) -> Result<UpdateInfo, String> {
    let rel: GhRelease = serde_json::from_str(raw).map_err(|e| format!("解析 Release 失败: {e}"))?;
    let latest_clean = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let cur_ver = Version::parse(CURRENT_VERSION).map_err(|e| e.to_string())?;
    let lat_ver = Version::parse(&latest_clean)
        .map_err(|e| format!("无效版本号 {latest_clean}: {e}"))?;

    let has_update = lat_ver > cur_ver;
    let setup_asset = rel
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with("-setup.exe") || n.ends_with(".exe")
        });
    let sha_asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"));

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean,
        has_update,
        release_url: rel.html_url,
        asset_name: setup_asset.map(|a| a.name.clone()),
        download_url: setup_asset.map(|a| a.browser_download_url.clone()),
        sha256_url: sha_asset.map(|a| a.browser_download_url.clone()),
        published_at: rel.published_at,
        notes: rel.body.unwrap_or_default(),
    })
}

pub async fn check_github_release() -> Result<UpdateInfo, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&url)
        .header("User-Agent", format!("PhantomInput/{CURRENT_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("GitHub 连接失败: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Ok(UpdateInfo {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            has_update: false,
            release_url: format!("https://github.com/{GITHUB_REPO}/releases"),
            asset_name: None,
            download_url: None,
            sha256_url: None,
            published_at: None,
            notes: String::new(),
        });
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub API 返回状态 {}", resp.status()));
    }

    let text = resp.text().await.map_err(|e| e.to_string())?;
    parse_release_from_json(&text)
}

pub async fn download_and_apply_update(app: AppHandle, info: UpdateInfo) -> Result<(), String> {
    let download_url = info
        .download_url
        .clone()
        .ok_or_else(|| "Release 中未包含 Windows 安装包".to_string())?;
    let asset_name = info
        .asset_name
        .clone()
        .unwrap_or_else(|| format!("PhantomInput_{}_x64-setup.exe", info.latest_version));

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;

    // 先拉取可选 SHA256SUMS.txt
    let expected_sha = if let Some(sha_url) = info.sha256_url.as_ref() {
        fetch_expected_sha256(&client, sha_url, &asset_name).await?
    } else {
        None
    };

    let resp = client
        .get(&download_url)
        .header("User-Agent", format!("PhantomInput/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("下载安装包失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载响应异常: {}", resp.status()));
    }

    let total = resp.content_length();
    let installer_path = std::env::temp_dir().join(format!("PhantomInput-update-{}.exe", info.latest_version));
    let mut file = tokio::fs::File::create(&installer_path)
        .await
        .map_err(|e| e.to_string())?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_percent: u8 = 0;
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let data = chunk.map_err(|e| format!("下载流中断: {e}"))?;
        file.write_all(&data).await.map_err(|e| e.to_string())?;
        hasher.update(&data);
        downloaded += data.len() as u64;

        let percent = total
            .map(|t| ((downloaded.saturating_mul(100)) / t.max(1)).min(100) as u8)
            .unwrap_or(0);
        if percent != last_percent {
            last_percent = percent;
            let _ = app.emit(
                "updater:progress",
                UpdateProgressEvent {
                    downloaded,
                    total,
                    percent,
                },
            );
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    let actual_hex = format!("{:x}", hasher.finalize());
    if let Some(expected) = expected_sha {
        if !actual_hex.eq_ignore_ascii_case(&expected) {
            let _ = std::fs::remove_file(&installer_path);
            return Err("安装包 SHA-256 校验不匹配".to_string());
        }
    }

    let head = std::fs::read(&installer_path).map_err(|e| e.to_string())?;
    if !head.starts_with(b"MZ") {
        let _ = std::fs::remove_file(&installer_path);
        return Err("下载文件非有效 Windows PE 安装包".to_string());
    }

    spawn_detached_updater(installer_path)?;
    app.exit(0);
    Ok(())
}

async fn fetch_expected_sha256(
    client: &reqwest::Client,
    sha_url: &str,
    asset_name: &str,
) -> Result<Option<String>, String> {
    let resp = client
        .get(sha_url)
        .header("User-Agent", format!("PhantomInput/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("获取校验文件失败: {e}"))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    for line in body.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 && parts[1].trim_start_matches('*').eq_ignore_ascii_case(asset_name) {
            return Ok(Some(parts[0].to_string()));
        }
    }
    Ok(None)
}

fn spawn_detached_updater(installer_path: PathBuf) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script_path = std::env::temp_dir().join("phantom_apply_update.ps1");
    let script = format!(
        "Start-Sleep -Milliseconds 1500\n\
         $p = Start-Process -FilePath '{}' -ArgumentList '/S' -Wait -PassThru\n\
         if ($p.ExitCode -eq 0 -and (Test-Path '{}')) {{ Start-Process -FilePath '{}' }}\n",
        installer_path.display().to_string().replace('\'', "''"),
        current_exe.display().to_string().replace('\'', "''"),
        current_exe.display().to_string().replace('\'', "''")
    );
    std::fs::write(&script_path, script).map_err(|e| e.to_string())?;

    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动更新器失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_release_and_matches_nsis() {
        let json = r#"{
          "tag_name": "v9.9.0",
          "html_url": "https://github.com/MIGO-OvO/PhantomInput/releases/tag/v9.9.0",
          "published_at": "2026-12-08T00:00:00Z",
          "body": "Release notes",
          "assets": [
            { "name": "PhantomInput_9.9.0_x64-setup.exe", "browser_download_url": "https://example.com/setup.exe" },
            { "name": "SHA256SUMS.txt", "browser_download_url": "https://example.com/SHA256SUMS.txt" }
          ]
        }"#;
        let info = parse_release_from_json(json).unwrap();
        assert!(info.has_update);
        assert_eq!(info.latest_version, "9.9.0");
        assert_eq!(info.asset_name.as_deref(), Some("PhantomInput_9.9.0_x64-setup.exe"));
        assert!(info.sha256_url.is_some());
    }
}
