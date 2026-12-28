//! Explicitly reviewed handoffs to local applications. Never accept URLs,
//! redirects, authorization headers or executable paths from a note or model.
use crate::camel::{Privacy, classify, permits_cloud};
use crate::{Activity, Answer, Consent, Error, Purpose, Result, Route};
use serde_json::{Value, json};
use std::{io::Read, path::Path, time::Duration};

const SPLASH_MODELS: &str = "http://127.0.0.1:8000/v1/models";
const SPLASH_READY: &str = "http://127.0.0.1:8000/ready";
const SPLASH_CHAT: &str = "http://127.0.0.1:8000/v1/chat/completions";

pub fn splash_model() -> Option<String> {
    detect_splash(request)
}

// Splash exposes the loaded model and possibly several aliases for it.
// Never offer an unrelated OpenAI-compatible process on the same port.
fn detect_splash(mut get: impl FnMut(&str, Option<&Value>) -> Result<Value>) -> Option<String> {
    let rows = get(SPLASH_MODELS, None).ok()?;
    let row = rows["data"]
        .as_array()?
        .iter()
        .find(|r| r["owned_by"] == "splash" && r["object"] == "model" && r["root"].is_null())?;
    let model = row["id"].as_str()?;
    if !valid_model(model) || get(SPLASH_READY, None).ok()?["status"] != "ready" {
        return None;
    }
    Some(model.to_owned())
}

const OLLAMA: &str = "http://127.0.0.1:11434/api/generate";
const COMFY: &str = "http://127.0.0.1:8188";
const MAX: u64 = 512 * 1024;

fn request(url: &str, payload: Option<&Value>) -> Result<Value> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(if matches!(url, SPLASH_MODELS | SPLASH_READY) {
            Duration::from_millis(950)
        } else {
            Duration::from_secs(120)
        }))
        .build()
        .into();
    let mut response = match payload {
        Some(value) => agent
            .post(url)
            .header("Content-Type", "application/json")
            .send(value.to_string()),
        None => agent.get(url).call(),
    }
    .map_err(|_| Error::Unavailable)?;
    if !response.status().is_success() {
        return Err(Error::Rejected);
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX)
        .read_to_vec()
        .map_err(|_| Error::TooLarge)?;
    serde_json::from_slice(&bytes).map_err(|_| Error::Rejected)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Image,
    Video,
    Audio,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Video => "Short video",
            Self::Audio => "Audio",
        }
    }
    pub fn variable(self) -> &'static str {
        match self {
            Self::Image => "SAKINA_COMFY_IMAGE_WORKFLOW",
            Self::Video => "SAKINA_COMFY_VIDEO_WORKFLOW",
            Self::Audio => "SAKINA_COMFY_AUDIO_WORKFLOW",
        }
    }
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Image => &["jpg", "jpeg", "png", "webp"],
            Self::Video => &["webm", "mp4", "mov", "gif", "mkv", "webp"],
            Self::Audio => &["mp3", "wav", "ogg", "flac", "m4a"],
        }
    }
}

#[derive(Clone, PartialEq)]
enum Backend {
    Ollama(String),
    Splash(String),
    Comfy(Format, Value),
}

#[derive(Clone, PartialEq)]
pub struct Job {
    label: String,
    prompt: String,
    backend: Backend,
}

fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 100
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_:/.-".contains(&b))
        && !model.to_ascii_lowercase().contains("cloud")
        && !model.starts_with("sk-")
        && classify(model) <= Privacy::Personal
}

impl Job {
    pub fn splash(model: &str, prompt: &str) -> Result<Self> {
        if !valid_model(model) {
            return Err(Error::NoModel);
        }
        validate(prompt)?;
        Ok(Self {
            label: format!("Splash · {model}"),
            prompt: prompt.into(),
            backend: Backend::Splash(model.into()),
        })
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn prompt(&self) -> &str {
        &self.prompt
    }

    pub fn ollama(model: &str, prompt: &str) -> Result<Self> {
        if !valid_model(model) {
            return Err(Error::NoModel);
        }
        validate(prompt)?;
        Ok(Self {
            label: format!("Ollama · {model}"),
            prompt: prompt.into(),
            backend: Backend::Ollama(model.into()),
        })
    }

    /// Trusted API workflow from a host-provided path. Prompt substitution is a
    /// single JSON string value, never interpolation into executable code or URLs.
    pub fn creative(format: Format, path: &Path, prompt: &str) -> Result<Self> {
        validate(prompt)?;
        if !path.is_absolute() || path.is_symlink() || !path.is_file() {
            return Err(Error::Unavailable);
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes))
            .map_err(|_| Error::Unavailable)?;
        if bytes.len() as u64 > MAX {
            return Err(Error::TooLarge);
        }
        let mut workflow: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Rejected)?;
        let mut replacements = 0;
        for node in workflow
            .as_object_mut()
            .ok_or(Error::Rejected)?
            .values_mut()
        {
            for (key, value) in node
                .get_mut("inputs")
                .and_then(Value::as_object_mut)
                .ok_or(Error::Rejected)?
            {
                if matches!(key.as_str(), "prompt" | "text") && value == "{{prompt}}" {
                    *value = Value::String(prompt.into());
                    replacements += 1;
                }
            }
        }
        if replacements != 1 {
            return Err(Error::Rejected);
        }
        // A workflow is user-supplied data too. Classify decoded content
        // so JSON escapes cannot hide a sensitive field.
        if private_workflow(&workflow) {
            return Err(Error::Denied);
        }
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(Error::Rejected)?;
        Ok(Self {
            label: format!("ComfyUI · {} · {filename}", format.label()),
            prompt: prompt.into(),
            backend: Backend::Comfy(format, workflow),
        })
    }

    pub fn run(
        self,
        route: Route,
        active: impl Fn() -> bool,
        authorize: impl FnOnce() -> bool,
        audit: impl FnMut(&Activity) -> Result<()>,
    ) -> Result<Answer> {
        self.execute(route, active, authorize, audit, request)
    }

    fn execute(
        self,
        route: Route,
        active: impl Fn() -> bool,
        authorize: impl FnOnce() -> bool,
        audit: impl FnMut(&Activity) -> Result<()>,
        mut transport: impl FnMut(&str, Option<&Value>) -> Result<Value>,
    ) -> Result<Answer> {
        // Local services can themselves forward prompts. They never participate
        // in automatic summaries or the on-device-only policy.
        if !route.allows_cloud()
            || !permits_cloud(route.policy(), classify(&self.prompt), true)
            || !active()
        {
            return Err(Error::Denied);
        }
        let mut activity =
            Activity::start(Purpose::Question, self.label.clone(), self.prompt.clone());
        activity.consent = Some(Consent::Reviewed);
        activity.run(audit, || {
            if !active() {
                return Err(Error::Interrupted);
            }
            if let Backend::Splash(model) = &self.backend
                && detect_splash(&mut transport).as_ref() != Some(model)
            {
                return Err(Error::SplashUnavailable);
            }
            // The review or source may have changed during the audit write.
            if !authorize() || !active() {
                return Err(Error::Denied);
            }
            let text = match self.backend {
                Backend::Comfy(kind, workflow) => {
                    let ack = transport(
                        &format!("{COMFY}/prompt"),
                        Some(&json!({"prompt":workflow})),
                    )?;
                    let id = ack["prompt_id"]
                        .as_str()
                        .and_then(|id| uuid::Uuid::parse_str(id).ok())
                        .ok_or(Error::Rejected)?
                        .to_string();
                    let url = format!("{COMFY}/history/{id}");
                    let start = std::time::Instant::now();
                    loop {
                        if !active() || start.elapsed() >= Duration::from_secs(1200) {
                            return Err(Error::Interrupted);
                        }
                        let history = transport(&url, None)?;
                        if let Some(record) = history.get(&id) {
                            let filename = output(kind, record).ok_or(Error::Rejected)?;
                            break format!("Saved by ComfyUI in its output folder · {filename}");
                        }
                        std::thread::sleep(Duration::from_millis(800));
                    }
                }
                Backend::Splash(model) => {
                    let answer = transport(
                        SPLASH_CHAT,
                        Some(&json!({"model":model,"max_tokens":2048,"stream":false,
                        "messages":[{"role":"user","content":self.prompt}]})),
                    )?;
                    let choice = &answer["choices"][0];
                    if choice["finish_reason"] != "stop" {
                        return Err(Error::Interrupted);
                    }
                    let text = choice["message"]["content"]
                        .as_str()
                        .ok_or(Error::Empty)?
                        .trim();
                    if text.is_empty() {
                        return Err(Error::Empty);
                    }
                    if text.len() > 32768 {
                        return Err(Error::TooLarge);
                    }
                    text.into()
                }
                Backend::Ollama(model) => {
                    let answer = transport(
                        OLLAMA,
                        Some(&json!({"model":model,"prompt":self.prompt,"stream":false})),
                    )?;
                    if answer["done"] != true {
                        return Err(Error::Interrupted);
                    }
                    let text = answer["response"].as_str().ok_or(Error::Empty)?.trim();
                    if text.is_empty() {
                        return Err(Error::Empty);
                    }
                    if text.len() > 32768 {
                        return Err(Error::TooLarge);
                    }
                    text.into()
                }
            };
            if !active() {
                return Err(Error::Interrupted);
            }
            Ok(Answer {
                text,
                model: self.label,
            })
        })
    }
}

// Inspect actual strings, including nested fields and escaped newlines.
// Numeric sampler seeds in a workflow are parameters, not user text.
fn private_workflow(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.iter().any(|(key, value)| {
            classify(&format!("{key}:")) > Privacy::Personal || private_workflow(value)
        }),
        Value::Array(items) => items.iter().any(private_workflow),
        Value::String(text) => classify(text) > Privacy::Personal,
        _ => false,
    }
}

fn validate(prompt: &str) -> Result<()> {
    if classify(prompt) > Privacy::Personal {
        return Err(Error::Denied);
    }
    if prompt.trim().is_empty() {
        return Err(Error::Empty);
    }
    if prompt.len() > 8192 {
        return Err(Error::TooLarge);
    }
    Ok(())
}

fn output(kind: Format, record: &Value) -> Option<String> {
    if record["status"]["status_str"] != "success" {
        return None;
    }
    let items = record["outputs"]
        .as_object()?
        .values()
        .flat_map(|node| {
            ["images", "gifs", "audio", "video", "videos"]
                .into_iter()
                .filter_map(move |group| node[group].as_array())
        })
        .flatten();
    for item in items {
        let Some(file) = item["filename"].as_str() else {
            continue;
        };
        let folder = item["subfolder"].as_str().unwrap_or("");
        if item["type"] != "output"
            || file.contains(['/', '\\'])
            || folder.starts_with('/')
            || folder.contains('\\')
            || folder.split('/').any(|part| part == "..")
            || file.chars().chain(folder.chars()).any(char::is_control)
            || !file.rsplit_once('.').is_some_and(|(_, ext)| {
                kind.extensions()
                    .contains(&ext.to_ascii_lowercase().as_str())
            })
        {
            continue;
        }
        return Some(if folder.is_empty() {
            file.into()
        } else {
            format!("{folder}/{file}")
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn protected_requests_are_denied_before_activity_or_network_access() {
        for input in [
            "What was my blood pressure?",
            "My password is: test-only-value",
        ] {
            assert!(matches!(Job::ollama("tiny", input), Err(Error::Denied)));
            let file = NamedTempFile::new().unwrap();
            assert!(matches!(
                Job::creative(Format::Image, file.path(), input),
                Err(Error::Denied)
            ));
        }
        assert!(private_workflow(
            &json!({"nodes":[{"auth_token":"example"}]})
        ));
        assert!(!private_workflow(&json!({"seed": 123456789123456_i64})));
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(
            br#"{"42":{"inputs":{"text":"{{prompt}}","caption":"First line\nbl\u006fod pressure"}}}"#,
        )
        .unwrap();
        assert!(matches!(
            Job::creative(Format::Video, file.path(), "A mountain"),
            Err(Error::Denied)
        ));
    }

    #[test]
    fn changed_permission_during_audit_blocks_send_even_when_smart_is_on() {
        let allowed = std::cell::Cell::new(true);
        let answer = Job::ollama("tiny", "Explain how the moon formed")
            .unwrap()
            .execute(
                Route::Smart,
                || true,
                || allowed.get(),
                |activity| {
                    assert_eq!(activity.consent, Some(Consent::Reviewed));
                    allowed.set(false);
                    Ok(())
                },
                |_, _| panic!("revoked after review"),
            );
        assert_eq!(answer, Err(Error::Denied));
    }

    #[test]
    fn a_local_service_cannot_bypass_policy_or_cancellation() {
        for route in [Route::Paused, Route::Local] {
            let result = Job::ollama("tiny:1b", "q").unwrap().execute(
                route,
                || true,
                || true,
                |_| panic!("no audit"),
                |_, _| panic!("no send"),
            );
            assert_eq!(result, Err(Error::Denied));
        }
        let active = std::cell::Cell::new(true);
        let result = Job::ollama("tiny:1b", "q").unwrap().execute(
            Route::LocalFirst,
            || active.get(),
            || true,
            |_| {
                active.set(false);
                Ok(())
            },
            |_, _| panic!("no send"),
        );
        assert_eq!(result, Err(Error::Interrupted));
        for model in ["https://other?", "gemma:cloud", "sk-fake", ""] {
            assert!(Job::ollama(model, "q").is_err())
        }
    }
    #[test]
    fn splash_checks_owner_readiness_and_reviewed_model_before_posting() {
        let model = "unsloth/Qwen4-35B-A3B-GGUF:UD-Q4_K_M";
        for (owner, ready, id) in [
            ("other", true, model),
            ("splash", false, model),
            ("splash", true, "changed"),
            ("splash", true, model),
        ] {
            let mut posted = false;
            let answer=Job::splash(model,"synthetic question").unwrap().execute(Route::LocalFirst,||true,||true,|_|Ok(()),|url,body| {
                match url {
                    SPLASH_MODELS => Ok(json!({"data":[{"id":id,"object":"model","owned_by":owner}]})),
                    SPLASH_READY => Ok(json!({"status":if ready {"ready"} else {"unavailable"}})),
                    SPLASH_CHAT => {
                        posted=true;
                        assert_eq!(body.unwrap()["messages"][0]["content"],"synthetic question");
                        Ok(json!({"choices":[{"finish_reason":"stop","message":{"content":"answer"}}]}))
                    }
                    _ => panic!()
                }
            });
            assert_eq!(posted, owner == "splash" && ready && id == model);
            assert_eq!(answer.is_ok(), posted);
        }
    }
    #[test]
    fn reviewed_prompt_is_the_only_user_data_sent_to_ollama() {
        let mut history = Vec::new();
        let result = Job::ollama("tiny:1b", "q")
            .unwrap()
            .execute(
                Route::Subscription,
                || true,
                || true,
                |a| {
                    history.push(a.clone());
                    Ok(())
                },
                |url, body| {
                    assert_eq!(url, OLLAMA);
                    assert_eq!(
                        body.unwrap(),
                        &json!({"model":"tiny:1b","prompt":"q","stream":false})
                    );
                    Ok(json!({"done":true,"response":"hello"}))
                },
            )
            .unwrap();
        assert_eq!(result.text, "hello");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].consent, Some(Consent::Reviewed));
        assert_eq!(history[1].response.as_deref(), Some("hello"));
    }
    #[test]
    fn creative_submission_binds_text_as_data_and_waits_for_the_same_job() {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(br#"{"42":{"class_type":"CLIPTextEncode","inputs":{"text":"{{prompt}}"}}}"#)
            .unwrap();
        for (kind, key, name) in [
            (Format::Image, "images", "moon.png"),
            (Format::Video, "gifs", "stars.mp4"),
            (Format::Audio, "audio", "bell.flac"),
        ] {
            let id = uuid::Uuid::new_v4().to_string();
            let prompt = "moon\",\"extra\": 2";
            let mut calls = 0;
            let result=Job::creative(kind,file.path(),prompt).unwrap().execute(
                Route::Smart,||true,||true,|_|Ok(()),|url,body|{
                    calls+=1;
                    if let Some(body)=body {
                        assert_eq!(url,format!("{COMFY}/prompt"));
                        assert_eq!(body["prompt"]["42"]["inputs"],json!({"text":prompt}));
                        return Ok(json!({"prompt_id":id}))
                    }
                    assert_eq!(url,format!("{COMFY}/history/{id}"));
                    Ok(json!({&id:{"status":{"status_str":"success"},"outputs":{"output":{key:[{"type":"output","filename":name,"subfolder":"mine"}]}}}}))
                }).unwrap();
            assert_eq!(calls, 2);
            assert!(result.text.ends_with(&format!("mine/{name}")));
        }
    }
    #[test]
    fn reject_ambiguous_templates_unrelated_outputs_and_traversal() {
        for inputs in [
            json!({}),
            json!({"text":"{{prompt}}","prompt":"{{prompt}}"}),
            json!({"url":"{{prompt}}"}),
        ] {
            let mut file = NamedTempFile::new().unwrap();
            write!(file, "{}", json!({"42":{"inputs":inputs}})).unwrap();
            assert!(Job::creative(Format::Image, file.path(), "word").is_err());
        }
        for (kind, name) in [
            ("temp", "image.png"),
            ("output", "wrong.mp3"),
            ("output", "../escape.png"),
        ] {
            let data = json!({"status":{"status_str":"success"},"outputs":{"1":{"images":[{"type":kind,"filename":name}]}}});
            assert!(output(Format::Image, &data).is_none());
        }
    }
    #[test]
    fn loopback_transport_never_follows_redirects() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dest = other.local_addr().unwrap();
        let responder = std::thread::spawn(move || {
            use std::io::BufRead;
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = std::io::BufReader::new(&stream);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() != 0 && !line.ends_with("\r\n\r\n") {}
            write!(stream,"HTTP/1.1 302 Found\r\nLocation: http://{dest}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        assert!(request(&format!("http://{addr}/"), None).is_err());
        responder.join().unwrap();
        other.set_nonblocking(true).unwrap();
        assert_eq!(
            other.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
