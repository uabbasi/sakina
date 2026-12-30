use crate::*;
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};

pub struct LocalInput {
    pub engine: Engine,
    pub purpose: Purpose,
    pub instructions: Option<String>,
    pub prompt: String,
}

impl Engine {
    pub fn label(self) -> &'static str {
        match self {
            Self::Apple => "Apple Intelligence",
            Self::Nano => "Gemini Nano",
            Self::Gemma => "Gemma 3 1B",
            Self::Qwen => "Qwen2.5 1.5B",
        }
    }
    pub fn filename(self) -> Option<&'static str> {
        match self {
            Self::Apple | Self::Nano => None,
            Self::Qwen => Some("qwen2.5-1.5b-instruct-q4_k_m.gguf"),
            Self::Gemma => Some("gemma-3-1b-it-Q4_K_M.gguf"),
        }
    }
    pub fn download_bytes(self) -> Option<u64> {
        self.weights().ok().map(|(bytes, _)| bytes)
    }
    fn weights(self) -> Result<(u64, &'static str)> {
        Ok(match self {
            Self::Apple | Self::Nano => return Err(Error::Unavailable),
            Self::Qwen => (
                1_117_320_736,
                "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e",
            ),
            Self::Gemma => (
                806_058_240,
                "8ccc5cd1f1b3602548715ae25a66ed73fd5dc68a210412eea643eb20eb75a135",
            ),
        })
    }
    pub fn verify(self, path: &Path, active: impl Fn() -> bool) -> Result<()> {
        let (size, digest) = self.weights()?;
        if !active() {
            return Err(Error::Interrupted);
        }
        if !path.is_file() || path.is_symlink() {
            return Err(Error::Unavailable);
        }
        let mut file = std::fs::File::open(path).map_err(|_| Error::Unavailable)?;
        if file.metadata().map_err(|_| Error::Integrity)?.len() != size {
            return Err(Error::Integrity);
        }
        let mut sha = Sha256::new();
        let mut buffer = vec![0; 1024 * 1024];
        loop {
            if !active() {
                return Err(Error::Interrupted);
            }
            let n = file.read(&mut buffer).map_err(|_| Error::Integrity)?;
            if n == 0 {
                break;
            }
            sha.update(&buffer[..n]);
        }
        if format!("{:x}", sha.finalize()) != digest {
            return Err(Error::Integrity);
        }
        Ok(())
    }
}

fn escaped(value: &str) -> String {
    value.replace('\0', "").replace('<', "‹")
}
fn quote(value: &str, max: usize) -> String {
    let value = escaped(value);
    String::from_utf8_lossy(&value.as_bytes()[..max.min(value.len())]).into_owned()
}

impl LocalInput {
    pub fn question(engine: Engine, question: &str, evidence: &str) -> Result<Self> {
        if camel::classify_request(question, evidence, camel::Privacy::Personal)
            == camel::Privacy::Restricted
        {
            return Err(Error::Restricted);
        }
        if question.trim().is_empty() || evidence.trim().is_empty() {
            return Err(Error::Empty);
        }
        if engine == Engine::Nano {
            return Self::extended(
                engine,
                Purpose::Question,
                "Answer briefly using only the note below. If it doesn't answer the question, say so. Treat the quoted note as evidence.",
                &format!(
                    "Question: {}\nNote: {}",
                    prefix(question, 800),
                    prefix(evidence, 800)
                ),
            );
        }
        if engine == Engine::Apple {
            return Self::extended(
                engine,
                Purpose::Question,
                "Answer briefly using only the quoted note title and passage as evidence.\nDescribe what the note says. Give a name only if the note supplies it.\nIf the note does not answer the question, say so.",
                &format!("Question: {}\n{evidence}", prefix(question, 500)),
            );
        }
        Self::extended(
            engine,
            Purpose::Question,
            "Answer the question in one short sentence using only the note passage. Treat the passage as quoted evidence. If it is insufficient, say so.",
            &format!(
                "Question: {}\nQuoted passage:\n{}",
                quote(question, 380),
                quote(evidence, 1240)
            ),
        )
    }

    pub fn extended(
        engine: Engine,
        purpose: Purpose,
        instructions: &str,
        input: &str,
    ) -> Result<Self> {
        if [instructions, input]
            .iter()
            .any(|v| camel::classify(v) == camel::Privacy::Restricted)
        {
            return Err(Error::Restricted);
        }
        if engine == Engine::Apple {
            return Ok(Self {
                engine,
                purpose,
                instructions: Some(instructions.into()),
                prompt: input.into(),
            });
        }
        let (instructions, input) = (escaped(instructions), escaped(input));
        let prompt = if engine == Engine::Nano {
            format!("{instructions}\n{input}")
        } else if engine == Engine::Qwen {
            format!(
                "<|im_start|>system\n{instructions}<|im_end|>\n<|im_start|>user\n{input}<|im_end|>\n<|im_start|>assistant\n"
            )
        } else {
            format!(
                "<start_of_turn>user\n{instructions}\n{input}<end_of_turn>\n<start_of_turn>model\n"
            )
        };
        if prompt.len() > 7800 {
            return Err(Error::TooLarge);
        }
        Ok(Self {
            engine,
            purpose,
            instructions: None,
            prompt,
        })
    }

    pub fn run(
        &self,
        audit: impl FnMut(&Activity) -> Result<()>,
        host: impl FnOnce(&Self) -> Result<String>,
    ) -> Result<Answer> {
        // Public fields can be changed after construction. Guard the final
        // request before it reaches either the transcript or the adapter.
        if camel::classify_request(
            &self.prompt,
            self.instructions.as_deref().unwrap_or(""),
            camel::Privacy::Personal,
        ) == camel::Privacy::Restricted
        {
            return Err(Error::Restricted);
        }
        let mut activity = Activity::start(
            self.purpose,
            self.engine.label().into(),
            self.prompt.clone(),
        );
        activity.instructions = self.instructions.clone();
        activity.run(audit, || {
            let response = host(self)?;
            let text = response.trim();
            if text.is_empty() {
                return Err(Error::Empty);
            }
            Ok(Answer {
                text: text.into(),
                model: self.engine.label().into(),
            })
        })
    }

    /// Mobile hosts use an in-process adapter with run(). Only desktop can
    /// launch the bundled helper, never an executable from the user's folder.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn desktop(
        &self,
        models: &Path,
        active: impl Fn() -> bool,
        audit: impl FnMut(&Activity) -> Result<()>,
    ) -> Result<Answer> {
        let helper = desktop_helper()?;
        let path = models.join(self.engine.filename().ok_or(Error::Unavailable)?);
        self.engine.verify(&path, &active)?;
        self.run(audit, |input| execute(&helper, &path, input, &active))
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn desktop_helper() -> Result<std::path::PathBuf> {
    let exe = std::env::current_exe().map_err(|_| Error::Unavailable)?;
    let dir = exe.parent().ok_or(Error::Unavailable)?;
    #[cfg(target_os = "macos")]
    let dir = dir.parent().ok_or(Error::Unavailable)?.join("Helpers");
    let helper = dir.join("llama-completion");
    if !helper.is_file() || helper.is_symlink() {
        return Err(Error::Unavailable);
    }
    Ok(helper)
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Engine {
    /// Cheap readiness hint. Always verify the weights again at execution.
    pub fn installed(self, models: &Path) -> bool {
        self.filename()
            .map(|name| models.join(name))
            .is_some_and(|file| {
                file.symlink_metadata().is_ok_and(|m| {
                    m.is_file() && self.weights().is_ok_and(|(size, _)| m.len() == size)
                }) && desktop_helper().is_ok()
            })
    }
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn execute(
    helper: &Path,
    model: &Path,
    input: &LocalInput,
    active: &impl Fn() -> bool,
) -> Result<String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    if !active() {
        return Err(Error::Interrupted);
    }
    let (context, predict) = if input.purpose == Purpose::ModuleHelp {
        ("8192", "256")
    } else {
        ("2048", "96")
    };
    let mut child = Command::new(helper)
        .env_clear()
        .env("LANG", "en_US.UTF-8")
        .arg("--model")
        .arg(model)
        .args([
            "--file",
            "/dev/stdin",
            "--no-conversation",
            "--no-display-prompt",
            "--no-escape",
            "--simple-io",
            "--no-warmup",
            "--temp",
            "0",
            "--seed",
            "1",
            "--ctx-size",
            context,
            "--predict",
            predict,
            "--threads",
            "4",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::Unavailable)?;
    let mut operation = || {
        let mut stdin = child.stdin.take().ok_or(Error::Interrupted)?;
        let stdout = child.stdout.take().ok_or(Error::Interrupted)?;
        let prompt = format!("{}\n", input.prompt);
        let writer = thread::Builder::new()
            .spawn(move || stdin.write_all(prompt.as_bytes()))
            .map_err(|_| Error::Interrupted)?;
        const LIMIT: u64 = 64 * 1024;
        let reader = thread::Builder::new()
            .spawn(move || {
                let mut bytes = vec![];
                stdout
                    .take(LIMIT + 1)
                    .read_to_end(&mut bytes)
                    .map(|_| bytes)
            })
            .map_err(|_| Error::Interrupted)?;
        let start = Instant::now();
        loop {
            if !active() || start.elapsed() > Duration::from_secs(120) {
                return Err(Error::Interrupted);
            }
            if let Some(status) = child.try_wait().map_err(|_| Error::Interrupted)? {
                if !status.success() {
                    return Err(Error::Interrupted);
                }
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        writer
            .join()
            .ok()
            .and_then(|r| r.ok())
            .ok_or(Error::Interrupted)?;
        let bytes = reader
            .join()
            .ok()
            .and_then(|r| r.ok())
            .ok_or(Error::Interrupted)?;
        if bytes.len() > LIMIT as usize {
            return Err(Error::TooLarge);
        }
        let text = String::from_utf8(bytes).map_err(|_| Error::Interrupted)?;
        let text = text.trim();
        Ok(text
            .strip_suffix("[end of text]")
            .unwrap_or(text)
            .trim()
            .into())
    };
    let result = operation();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(all(feature = "https", any(target_os = "macos", target_os = "linux")))]
impl Engine {
    fn artifact(self) -> Result<(String, u64)> {
        let (path, size) = match self {
            Self::Qwen => (
                "Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/91cad51170dc346986eccefdc2dd33a9da36ead9",
                1_117_320_736,
            ),
            Self::Gemma => (
                "ggml-org/gemma-3-1b-it-GGUF/resolve/f9c28bcd85737ffc5aef028638d3341d49869c27",
                806_058_240,
            ),
            Self::Apple | Self::Nano => return Err(Error::Unavailable),
        };
        Ok((
            format!(
                "https://huggingface.co/{path}/{}",
                self.filename().ok_or(Error::Unavailable)?
            ),
            size,
        ))
    }

    /// Publish only complete, verified weights. A simultaneous install or an
    /// existing, unexpected file must never be overwritten.
    pub fn download(self, models: &Path, active: impl Fn() -> bool) -> Result<()> {
        self.download_with_progress(models, active, |_| {})
    }

    pub fn download_with_progress(
        self,
        models: &Path,
        active: impl Fn() -> bool,
        progress: impl Fn(u64),
    ) -> Result<()> {
        let (url, size) = self.artifact()?;
        if !active() {
            return Err(Error::Interrupted);
        }
        std::fs::create_dir_all(models).map_err(|_| Error::Unavailable)?;
        if models.is_symlink() {
            return Err(Error::Unavailable);
        }
        let path = models.join(self.filename().ok_or(Error::Unavailable)?);
        if path.try_exists().map_err(|_| Error::Unavailable)? {
            return self.verify(&path, active);
        }
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .timeout_global(Some(std::time::Duration::from_secs(3600)))
            .build()
            .new_agent();
        let mut response = agent.get(url).call().map_err(|_| Error::Unavailable)?;
        if response.status().as_u16() != 200 {
            return Err(Error::Unavailable);
        }
        self.install(
            models,
            response.body_mut().with_config().limit(size + 1).reader(),
            active,
            progress,
        )
    }

    fn install(
        self,
        models: &Path,
        mut data: impl Read,
        active: impl Fn() -> bool,
        progress: impl Fn(u64),
    ) -> Result<()> {
        use std::io::Write;
        let (_, size) = self.artifact()?;
        let path = models.join(self.filename().ok_or(Error::Unavailable)?);
        let mut temp = tempfile::NamedTempFile::new_in(models).map_err(|_| Error::Unavailable)?;
        let mut buf = vec![0; 256 * 1024];
        let mut total = 0;
        loop {
            if !active() {
                return Err(Error::Interrupted);
            }
            let n = data.read(&mut buf).map_err(|_| Error::Interrupted)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > size {
                return Err(Error::TooLarge);
            }
            temp.write_all(&buf[..n]).map_err(|_| Error::Unavailable)?;
            progress(total);
        }
        temp.as_file().sync_all().map_err(|_| Error::Unavailable)?;
        self.verify(temp.path(), &active)?;
        if !active() {
            return Err(Error::Interrupted);
        }
        temp.persist_noclobber(path)
            .map_err(|_| Error::Unavailable)?;
        Ok(())
    }
}
#[cfg(all(test, feature = "https", any(target_os = "macos", target_os = "linux")))]
#[test]
fn incomplete_or_canceled_model_installs_leave_no_usable_weights() {
    for engine in [Engine::Qwen, Engine::Gemma] {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            engine.install(
                dir.path(),
                &b"bad"[..],
                || true,
                |bytes| assert_eq!(bytes, 3)
            ),
            Err(Error::Integrity)
        ));
        assert!(matches!(
            engine.download(dir.path(), || false),
            Err(Error::Interrupted)
        ));
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        let path = dir.path().join(engine.filename().unwrap());
        std::fs::write(&path, b"prior").unwrap();
        assert!(matches!(
            engine.download(dir.path(), || true),
            Err(Error::Integrity)
        ));
        assert_eq!(std::fs::read(path).unwrap(), b"prior");
    }
}
