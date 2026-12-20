//! Porting src/lib/uploader.js (bagian yang dipakai plugin aktif:
//! UguuSe untuk toimg; sisanya disediakan setara).

use reqwest::multipart::{Form, Part};

pub async fn uguu_se(http: &reqwest::Client, bytes: Vec<u8>) -> anyhow::Result<String> {
    let form = Form::new().part(
        "files[]",
        Part::bytes(bytes)
            .file_name("file.webp")
            .mime_str("image/webp")?,
    );
    let resp: serde_json::Value = http
        .post("https://uguu.se/upload.php")
        .multipart(form)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    resp.pointer("/files/0/url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow::anyhow!("uguu.se tidak mengembalikan URL"))
}

pub async fn catbox(http: &reqwest::Client, bytes: Vec<u8>, name: &str) -> anyhow::Result<String> {
    let form = Form::new()
        .text("reqtype", "fileupload")
        .text("userhash", "")
        .part("fileToUpload", Part::bytes(bytes).file_name(name.to_string()));
    let text = http
        .post("https://catbox.moe/user/api.php")
        .multipart(form)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    Ok(text.trim().to_string())
}

pub async fn telegraph(http: &reqwest::Client, bytes: Vec<u8>) -> anyhow::Result<String> {
    let form = Form::new().part(
        "file",
        Part::bytes(bytes)
            .file_name("file.jpg")
            .mime_str("image/jpeg")?,
    );
    let resp: serde_json::Value = http
        .post("https://telegra.ph/upload")
        .multipart(form)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    resp.pointer("/0/src")
        .and_then(|v| v.as_str())
        .map(|s| format!("https://telegra.ph{s}"))
        .ok_or_else(|| anyhow::anyhow!("telegra.ph tidak mengembalikan URL"))
}
