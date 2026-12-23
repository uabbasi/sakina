//! Local, conservative classification of free text. These are language
//! heuristics, so source labels remain essential even for short excerpts.
use super::Privacy;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static CREDENTIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:^|[^a-z0-9])(?:passwords?|passphrases?|passcodes?|passwd|pwd|bearer|credentials?|ssn|otp|totp|pin|cvv|cvc|",
        r"(?:api|private|access|secret|signing|encryption|recovery|ssh)[\s_.-]*keys?|",
        r"(?:access|personal|refresh|session|id|auth|api|bearer)[\s_.-]*tokens?|",
        r"(?:client|api|oauth)[\s_.-]*secrets?|",
        r"(?:one[\s-]*time|backup|security|recovery|verification|authenticator|2fa|login)[\s_.-]*codes?|",
        r"(?:seed|recovery|mnemonic)[\s_.-]*phrases?|social security (?:number|no))\b|",
        r#"(?:^|[^a-z0-9])(?:token|secret|authorization|cookie)["']?\s*[:=]|"#,
        r"(?:^|[^a-z0-9])(?:sk-|[sr]k_(?:live|test)_|gh[pousr]_|github_pat_|glpat-|xox[baprs]-|ya29\.)[\w.-]+|",
        r"\b(?:akia|asia)[a-z0-9]{16}\b|\baiza[\w-]{30,}|\beyj[\w-]+\.eyj[\w-]+\.[\w-]+|",
        r"\b\d{3}[- ]\d{2}[- ]\d{4}\b|\b(?:\d[ -]?){12,18}\d\b|",
        r"://[^\s/@]+:[^\s/@]+@"
    )).unwrap()
});

static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:^|[^a-z0-9])(?:health(?:care)?|medical|doctors?|patients?|dentists?|physicians?|hospital|clinic|diagnos\w*|",
        r"therap\w*|psychiatr\w*|psycholog\w*|counsel\w*|mental|anxi\w*|depress\w*|stress\w*|",
        r"symptom\w*|medication\w*|medicines?|prescriptions?|doses?|allerg\w*|disease\w*|",
        r"blood|glucose|diabet\w*|heart|bpm|insulin|lab results?|sleep|mood|weight|bmi|",
        r"pregnan\w*|headaches?|fever|pain|cancer|sick|fitbit|workouts?|calories?|fasting|",
        r"family|families|relatives?|parents?|mom|mum|dad|mother|father|sisters?|brothers?|",
        r"wife|husband|spouse|partner|daughters?|sons?|child(?:ren)?|kids?|bab(?:y|ies)|",
        r"grand(?:parents?|mother|father|kids?|children)|divorce|relationships?|",
        r"financ\w*|money|salary|salaries|income|paycheck|payroll|pension|savings?|",
        r"spend\w*|spent|afford|budget\w*|retir\w*|net worth|invest\w*|portfolio|stocks?|",
        r"bank\w*|checking account|balances?|mortgage\w*|credit|debit|loans?|debts?|",
        r"tax(?:es|able)?|401\s*\(?k|ira|passport|driver[’']?s licen[sc]e)\b|[$€£¥]\s*\d"
    )).unwrap()
});

// Only complete questions with a closed vocabulary can travel automatically.
// Adding a topic opens that exact phrase. Never append an arbitrary noun,
// quoted paragraph, name, URL, address, file path or instruction to the match.
static GENERAL: LazyLock<Regex> = LazyLock::new(|| {
    let topic = concat!(
        "(?:quantum (?:computing|mechanics|physics)|gravity|photosynthesis|electricity|",
        "magnetism|relativity|black holes|evolution|the solar system|the water cycle|",
        "the speed of light|light|sound|climate change|the internet|machine learning|",
        "artificial intelligence|ai|large language models|neural networks|rust|python|",
        "programming|algorithms|calculus|algebra|geometry|probability|statistics|",
        "democracy|philosophy|history|music|art|space|rainbows|seasons|volcanoes)"
    );
    let pattern = format!(
        concat!(
            r"\A(?:please )?(?:",
            "(?:explain|describe|define|what is|what are|what's|tell me about) {topic}(?: in simple terms)?|",
            "how (?:do|does) {topic} work|",
            "(?:help me )?write (?:a |an )?(?:short )?",
            "(?:presentation|article|essay|poem|story|introduction|overview) about {topic}|",
            "(?:what is|what's) the capital of ",
            "(?:france|spain|italy|germany|japan|canada|australia|india|england|the united states)|",
            "why (?:do seasons change|is the sky blue|is the ocean blue|do leaves change colou?r)|",
            "how do (?:rainbows form|airplanes fly|plants grow|birds fly)|",
            "who wrote (?:hamlet|romeo and juliet|pride and prejudice)|",
            "tell me a (?:short |funny )?joke|",
            "(?:what is |calculate )?[0-9]{{1,3}} ?[+*] ?[0-9]{{1,3}}",
            r")[?.!]?\z"
        ),
        topic = topic
    );
    Regex::new(&pattern).unwrap()
});

/// Unknown input is personal even if no sensitive marker was recognized.
/// Normalize only to detect more sensitive data. A transformation of private
/// input must never broaden the set of messages eligible for cloud use.
pub fn classify(text: &str) -> Privacy {
    let normalized: String = text.nfkc()
        .filter(|ch| !matches!(ch, '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        .flat_map(char::to_lowercase)
        .collect();
    if CREDENTIAL.is_match(&normalized) {
        Privacy::Restricted
    } else if SENSITIVE.is_match(&normalized) {
        Privacy::Sensitive
    } else if text.is_ascii() && GENERAL.is_match(&text.to_ascii_lowercase()) {
        Privacy::Public
    } else {
        Privacy::Personal
    }
}
