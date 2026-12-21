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
            Self::Gemma => "Gemma 3 1B",
            Self::Qwen => "Qwen2.5 1.5B",
        }
    }
    pub fn filename(self) -> Option<&'static str> {
        match self {
            Self::Apple => None,
            Self::Qwen => Some("qwen2.5-1.5b-instruct-q4_k_m.gguf"),
            Self::Gemma => Some("gemma-3-1b-it-Q4_K_M.gguf"),
        }
    }
    pub fn verify(self, path: &Path, active: impl Fn() -> bool) -> Result<()> {
        let (size, digest) = match self {
            Self::Apple => return Err(Error::Unavailable),
            Self::Qwen => (
                1_117_320_736,
                "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e",
            ),
            Self::Gemma => (
                806_058_240,
                "8ccc5cd1f1b3602548715ae25a66ed73fd5dc68a210412eea643eb20eb75a135",
            ),
        };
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
        if question.trim().is_empty() || evidence.trim().is_empty() {
            return Err(Error::Empty);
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
        if engine == Engine::Apple {
            return Ok(Self {
                engine,
                purpose,
                instructions: Some(instructions.into()),
                prompt: input.into(),
            });
        }
        let (instructions, input) = (escaped(instructions), escaped(input));
        let prompt = if engine == Engine::Qwen {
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
        let exe = std::env::current_exe().map_err(|_| Error::Unavailable)?;
        let dir = exe.parent().ok_or(Error::Unavailable)?;
        #[cfg(target_os = "macos")]
        let dir = dir.parent().ok_or(Error::Unavailable)?.join("Helpers");
        let helper = dir.join("llama-completion");
        if !helper.is_file() || helper.is_symlink() {
            return Err(Error::Unavailable);
        }
        let path = models.join(self.engine.filename().ok_or(Error::Unavailable)?);
        self.engine.verify(&path, &active)?;
        self.run(audit, |input| execute(&helper, &path, input, &active))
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
