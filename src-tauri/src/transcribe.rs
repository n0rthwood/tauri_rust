use anyhow::{Context, Result};
use reqwest::multipart;

fn endpoint_for_provider(provider: &str) -> &'static str {
    match provider {
        "groq" => "https://api.groq.com/openai/v1/audio/transcriptions",
        "fw24" => "http://172.30.3.24:8765/transcribe",
        "fw229" => "http://172.30.3.229:8765/transcribe",
        _ => "https://api.openai.com/v1/audio/transcriptions",
    }
}

fn is_self_hosted(provider: &str) -> bool {
    matches!(provider, "fw24" | "fw229")
}

fn default_model_for_provider(provider: &str) -> &'static str {
    match provider {
        "groq" => "whisper-large-v3-turbo",
        "fw24" | "fw229" => "large-v3",
        _ => "whisper-1",
    }
}

/// Validate API key by sending a tiny silent WAV to the transcription endpoint.
pub async fn validate_api_key(client: &reqwest::Client, api_key: &str, provider: &str) -> Result<()> {
    if is_self_hosted(provider) {
        // For self-hosted, just check the health endpoint
        let base = endpoint_for_provider(provider).replace("/transcribe", "/health");
        let resp = client.get(&base).send().await.context("Network error: cannot reach server")?;
        if !resp.status().is_success() {
            anyhow::bail!("Server not healthy");
        }
        return Ok(());
    }

    let wav = generate_silent_wav();
    let file_part = multipart::Part::bytes(wav)
        .file_name("test.wav")
        .mime_str("audio/wav")?;
    let model = default_model_for_provider(provider);
    let form = multipart::Form::new()
        .part("file", file_part)
        .text("model", model.to_string());

    let endpoint = endpoint_for_provider(provider);
    let resp = client
        .post(endpoint)
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await
        .context("Network error")?;

    if resp.status() == 401 {
        anyhow::bail!("Invalid API key");
    }
    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("{}", body);
    }
    Ok(())
}

/// Generate a minimal valid WAV file (0.5s silence, 16kHz mono 16-bit).
fn generate_silent_wav() -> Vec<u8> {
    let sample_rate: u32 = 16000;
    let num_samples: u32 = sample_rate / 2; // 0.5 seconds
    let data_size = num_samples * 2; // 16-bit = 2 bytes per sample
    let file_size = 36 + data_size;

    let mut buf = Vec::with_capacity(file_size as usize + 8);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    buf.extend_from_slice(&2u16.to_le_bytes()); // block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.resize(buf.len() + data_size as usize, 0); // silence
    buf
}

pub async fn transcribe_audio(
    client: &reqwest::Client,
    api_key: &str,
    model: &str,
    wav_data: Vec<u8>,
    language: Option<&str>,
    provider: &str,
) -> Result<String> {
    let file_part = multipart::Part::bytes(wav_data)
        .file_name("audio.wav")
        .mime_str("audio/wav")?;

    let mut form = multipart::Form::new()
        .part("file", file_part);

    // Self-hosted Faster Whisper doesn't use "model" field
    if !is_self_hosted(provider) {
        form = form.text("model", model.to_string());
    }

    if let Some(lang) = language {
        if lang != "auto" {
            form = form.text("language", lang.to_string());
        }
    }

    let endpoint = endpoint_for_provider(provider);
    let mut req = client.post(endpoint);
    if !is_self_hosted(provider) {
        req = req.bearer_auth(api_key);
    }
    let resp = req
        .multipart(form)
        .send()
        .await
        .context("Failed to send transcription request")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("API error {}: {}", status, body);
    }

    let json: serde_json::Value = resp.json().await.context("Failed to parse API response")?;
    let text = json["text"]
        .as_str()
        .context("Missing 'text' field in response")?
        .to_string();

    Ok(text)
}
