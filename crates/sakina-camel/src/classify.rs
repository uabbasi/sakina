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
        r"(?:seed|recovery|mnemonic)[\s_.-]*phrases?|social security (?:number|no)|",
        r"(?:credit card|debit card|routing|bank account|passport)[\s_.-]*numbers?)(?:\b|_)|",
        r#"(?:^|[^a-z0-9])(?:token|secret|authorization|cookie)["']?\s*[:=]|"#,
        r"(?:^|[^a-z0-9])(?:sk-|[sr]k_(?:live|test)_|gh[pousr]_|github_pat_|glpat-|xox[baprs]-|ya29\.)[\w.-]+|",
        r"\b(?:akia|asia)[a-z0-9]{16}\b|\baiza[\w-]{30,}|\beyj[\w-]+\.eyj[\w-]+\.[\w-]+|",
        r"\b\d{3}[- ]\d{2}[- ]\d{4}\b|\b(?:\d[ -]?){12,18}\d\b|",
        r"://[^\s/@]+:[^\s/@]+@"
    )).unwrap()
});

static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:^|[^a-z0-9])(?:private|sensitive|confidential|journals?|diar(?:y|ies)|",
        r"health(?:care)?|medical|doctors?|patients?|dentists?|physicians?|hospital|clinic|diagnos\w*|",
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
        r"tax(?:es|able)?|401\s*\(?k|ira|passport|driver[’']?s licen[sc]e)(?:\b|_)|[$€£¥]\s*\d"
    )).unwrap()
});

// Only complete questions with a closed vocabulary can travel automatically.
// Adding a topic opens that exact phrase. Never append an arbitrary noun,
// quoted paragraph, name, URL, address, file path or instruction to the match.
static GENERAL: LazyLock<Regex> = LazyLock::new(|| {
    let topic = concat!(
        "(?:(?:the )?(?:basics of |history of |benefits of |applications of |",
        "advantages of |disadvantages of |pros and cons of )?(?:",
        "quantum (?:computing|mechanics|physics)|gravity|photosynthesis|electricity|",
        "magnetism|relativity|black holes|evolution|solar system|water cycle|",
        "speed of light|light|sound|climate change|renewable energy|solar energy|",
        "astronomy|space|universe|stars|sun|moon|earth|mars|saturn|planets|",
        "physics|astronauts|chemistry|biology|atoms|molecules|energy|",
        "internet|computers|computer science|machine learning|deep learning|",
        "artificial intelligence|ai|large language models|neural networks|",
        "rust|python|java|javascript|typescript|sql|html|css|databases|",
        "programming|algorithms|calculus|algebra|geometry|probability|statistics|",
        "democracy|philosophy|(?:ancient |modern |world )?history|poetry|",
        "music|art|literature|photography|architecture|painting|sculpture|",
        "rainbows|clouds|rain|snow|wind|water|seasons|spring|summer|fall|winter|",
        "volcanoes|nature|mountains|rivers|oceans?|trees|flowers|forests|",
        "dogs|cats|birds|bees|whales|dolphins|butterflies|dinosaurs))"
    );
    let pattern = format!(
        concat!(
            r"\A(?:please |(?:could|can|would) you (?:please )?)?(?:",
            "(?:explain|describe|define|summari[sz]e|what is|what are|what's|",
            "tell me about|teach me about|give me (?:an overview|examples) of) {topic}|",
            "how (?:do|does) {topic} work|",
            "(?:what is|what's) the difference between {topic} and {topic}|",
            "compare {topic} (?:and|with|to|vs) {topic}|",
            "(?:help me )?(?:write|draft|create|give me) (?:a |an )?(?:short |brief )?",
            "(?:presentation|article|essay|poem|haiku|story|introduction|overview|lesson plan|",
            "outline|song|speech|tutorial) (?:about|on|to) {topic}|",
            "(?:what is|what's) the capital of ",
            "(?:france|spain|italy|germany|japan|canada|australia|india|england|the united states)|",
            "why (?:do seasons change|is the sky blue|is the ocean blue|do leaves change colou?r)|",
            "how do (?:rainbows form|airplanes fly|plants grow|birds fly)|",
            "who wrote (?:hamlet|romeo and juliet|pride and prejudice)|",
            "(?:how (?:do i|to) (?:make|cook|bake)|give me a recipe for) ",
            "(?:pancakes|(?:sourdough )?bread|coffee|tea|rice|pasta|pizza|eggs|cookies)|",
            "tell me a (?:short |funny )?joke|",
            "(?:what is |calculate )?[0-9]{{1,3}} ?[+*] ?[0-9]{{1,3}}",
            r")(?: in simple terms| in plain english| for beginners)?[?.!]?\z"
        ),
        topic = topic
    );
    Regex::new(&pattern).unwrap()
});

/// `#noai` anywhere, or `noai` as a tag property or tag list item, which is
/// how Obsidian stores a tag without its `#`.
static NO_AI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)#noai|^\s*tags?\s*:.*\bnoai\b|^\s*-\s+["']?noai["']?\s*$"#).unwrap()
});

/// Unknown input is personal even if no sensitive marker was recognized.
/// Normalize only to detect more sensitive data. A transformation of private
/// input must never broaden the set of messages eligible for cloud use.
pub fn classify(text: &str) -> Privacy {
    let normalized = if text.is_ascii() {
        text.to_ascii_lowercase()
    } else {
        text.nfkc()
            .filter(|ch| {
                !matches!(ch,
                    '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' |
                    '\u{2060}'..='\u{206f}' | '\u{feff}'
                )
            })
            .flat_map(char::to_lowercase)
            .collect()
    };
    if NO_AI.is_match(&normalized) || CREDENTIAL.is_match(&normalized) {
        Privacy::Restricted
    } else if SENSITIVE.is_match(&normalized) {
        Privacy::Sensitive
    } else if text.is_ascii() && GENERAL.is_match(&normalized) {
        Privacy::Public
    } else {
        Privacy::Personal
    }
}
