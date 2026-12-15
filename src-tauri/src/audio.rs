//! 从有道词典的发音接口获取真人发音 mp3（美音）。
//! 注：这是有道网页版使用的公开接口，非官方 API；拿不到时前端会回退到系统语音。

use std::time::Duration;

const VOICE_API: &str = "https://dict.youdao.com/dictvoice";

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("flashcard-desktop")
        .build()
        .expect("构建 HTTP 客户端失败")
}

#[derive(Debug, PartialEq)]
enum Outcome {
    /// 返回的是音频
    Audio,
    /// 接口正常应答，但没有这个词的发音（返回 JSON 错误）
    NotFound,
    /// 其他异常（服务出错等）
    Failed,
}

fn classify(status: u16, content_type: &str) -> Outcome {
    let ct = content_type.to_ascii_lowercase();
    if (200..300).contains(&status) && ct.starts_with("audio/") {
        Outcome::Audio
    } else if ct.contains("json") {
        Outcome::NotFound
    } else {
        Outcome::Failed
    }
}

/// 下载单词的真人发音。
/// - `Ok(Some(bytes))`：拿到了 mp3
/// - `Ok(None)`：没有这个词的发音
/// - `Err`：网络等错误（例如离线）
pub async fn download(client: &reqwest::Client, word: &str) -> Result<Option<Vec<u8>>, String> {
    let url = format!("{VOICE_API}?type=2&audio={}", urlencode(word));
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    match classify(status.as_u16(), &content_type) {
        Outcome::Audio => {
            let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
            Ok(Some(bytes.to_vec()))
        }
        Outcome::NotFound => Ok(None),
        Outcome::Failed => Err(format!("发音接口返回 {status}")),
    }
}

/// 对查询参数做百分号编码（单词里可能有空格、撇号等）。
pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_responses() {
        assert_eq!(classify(200, "audio/mpeg"), Outcome::Audio);
        assert_eq!(
            classify(500, "application/json;charset=UTF-8"),
            Outcome::NotFound
        );
        assert_eq!(classify(200, "application/json"), Outcome::NotFound);
        assert_eq!(classify(502, "text/html"), Outcome::Failed);
        assert_eq!(classify(404, "audio/mpeg"), Outcome::Failed);
    }

    #[test]
    fn encodes_word() {
        assert_eq!(urlencode(" ice cream "), "ice%20cream");
        assert_eq!(urlencode("don't"), "don%27t");
    }
}
