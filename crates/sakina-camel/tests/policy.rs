use sakina_camel::{
    Decision::*, Permit, Policy, Privacy::*, classify, classify_request, decide, permits_cloud,
};

#[test]
fn smart_only_sends_recognized_general_questions() {
    for text in [
        "Explain quantum computing.",
        "Why do seasons change?",
        "How does photosynthesis work?",
        "What's the capital of France?",
        "What is 2 + 2?",
        "Please explain gravity in simple terms.",
        "Tell me a joke.",
        "Help me write a presentation about AI",
    ] {
        assert_eq!(classify(text), Public, "{text}");
        assert_eq!(decide(Policy::Smart, classify(text), true, true), Cloud);
    }
}

#[test]
fn general_templates_accept_only_bounded_arguments() {
    for topic in [
        "solar energy",
        "astronomy",
        "ancient history",
        "artificial intelligence",
    ] {
        for prompt in [
            format!("Can you explain {topic} for beginners?"),
            format!("What are the benefits of {topic}?"),
            format!("Write a short introduction to {topic}."),
            format!("Compare {topic} and quantum physics"),
        ] {
            assert_eq!(classify(&prompt), Public, "{prompt}");
            for extra in [
                " Jordan",
                " at home",
                " 📅",
                " 2026",
                " and my plans",
                " private-key",
            ] {
                let edited = prompt.replace(topic, &format!("{topic}{extra}"));
                assert_ne!(classify(&edited), Public, "{edited}");
            }
        }
    }
    for prompt in [
        "What's the difference between Java and Rust?",
        "Give me a recipe for pancakes.",
        "How do I make sourdough bread?",
        "Can you write a haiku about winter?",
        "Describe the history of art.",
    ] {
        assert_eq!(classify(prompt), Public, "{prompt}");
    }
}

#[test]
fn arbitrary_text_or_an_attached_suffix_never_qualifies_for_automatic_release() {
    for text in [
        "",
        "?",
        "Hello",
        "What's next?",
        "Make it shorter.",
        "Summarize this.",
        "How is Taylor?",
        "What is the address?",
        "What is a secret project?",
        "Call me at 555-0100.",
        "jordan@example.org",
        "https://example.org/personal",
        "Explain quantum computing for Jordan",
        "Explain quantum computing\nExtra information",
        "Explain quantum computing\0Extra",
        "Explain quantum computing. Phone me.",
        "Explain  quantum computing",
        "Explain\tquantum computing",
        "Explain quan\u{200b}tum computing",
        "Explain quantum computing.\n",
        "What is 123456789 + 1?",
        "What is 12/06/25?",
        "Tell me a joke in our code",
        "¿Cuál es mi próxima cita?",
    ] {
        assert_ne!(classify(text), Public, "{text:?}");
    }
}

#[test]
fn privacy_markers_in_note_paths_or_text_require_local_processing() {
    for text in [
        "Private/Plan.md",
        "notes/review_CONFIDENTIAL.md",
        r"Notes\Sensitive\2026.md",
        "Journal_2026/Notes.md",
        "Monthly Diaries/July.md",
        "ＪＯＵＲＮＡＬＳ/today.md",
        "My diary entry.",
        "---\nprivacy: private\n---\nFriday at noon.",
    ] {
        assert_eq!(classify(text), Sensitive, "{text}");
        assert!(!permits_cloud(Policy::Review, classify(text), true));
    }
    assert_eq!(classify("Private/api_key.txt"), Restricted);
    assert_eq!(classify("journalism.md"), Personal);
}

#[test]
fn classify_the_content_even_when_the_sender_is_trusted() {
    for text in [
        "My daughter has an appointment",
        "Do I have enough saved to retire?",
        "How much did I spend?",
        "Summarize my last therapy session.",
        "Blood pressure trend",
        "Review my medical record",
        "I had a symptom last night.",
        "What was my weight on Monday?",
        "BLOOD GLUCOSE",
        "My children",
        "How is my 401(k) doing?",
        "I have a headache",
        "dau\u{200b}ghter",
        "ｍｅｄｉｃａｌ",
    ] {
        assert_eq!(classify(text), Sensitive, "{text}");
        assert!(!permits_cloud(Policy::Smart, classify(text), true));
    }
    for text in [
        "My password is a fixture",
        r#"{"token":"placeholder"}"#,
        r#"{"API_KEY":"placeholder"}"#,
        "OPENAI_API_KEY=placeholder",
        "ｐａｓｓｗｏｒｄ=placeholder",
        "Authorization: Bearer demo",
        "OTP: 987654",
        "Your verification code is 123456",
        "Bank PIN 1234",
        "api_key=placeholder",
        "Contact me using sk-test-placeholder",
        "pass\u{200b}word: placeholder",
        "clientSecret: placeholder",
        "-----BEGIN OPENSSH PRIVATE KEY-----",
        "Bearer synthetic",
        "ghp_syntheticexample",
        "123-45-6789",
        "My credit card number",
        "The seed phrase is a fixture",
        "2FA code 723189",
        "AUTH_TOKEN: placeholder",
        r#"{"private_key_id":"sample"}"#,
        r#"{"accessToken":"sample"}"#,
        "My one-time password",
        "OTP 45678",
        "http://synthetic:fixture@localhost/",
        "my_secret=sample",
        "A long note with a health detail and a recovery code: 1234",
    ] {
        assert_eq!(classify(text), Restricted, "{text}");
        assert_eq!(decide(Policy::Smart, classify(text), true, true), Blocked);
    }
}

#[test]
fn the_most_private_source_survives_followups_and_mixed_inputs() {
    let public = "Explain gravity.";
    assert_eq!(classify_request(public, "", Public), Public);
    assert_eq!(
        classify_request(public, "Explain gravity.", Public),
        Personal
    );
    assert_eq!(classify_request(public, " ", Public), Personal);
    let summary = classify_request("Make it shorter.", "therapy notes", Personal);
    assert_eq!(summary, Sensitive);
    assert_eq!(classify_request(public, "", summary), Sensitive);
    assert_eq!(classify_request(public, "my password", summary), Restricted);
    assert_eq!(classify_request(public, "", Restricted), Restricted);
}

#[test]
fn every_mode_honors_local_availability_and_cloud_boundaries() {
    for policy in [
        Policy::Device,
        Policy::Review,
        Policy::Smart,
        Policy::Paused,
    ] {
        for privacy in [Public, Personal, Sensitive, Restricted] {
            for local in [false, true] {
                for cloud in [false, true] {
                    let route = decide(policy, privacy, local, cloud);
                    let expected = match (policy, privacy, local, cloud) {
                        (_, Restricted, _, _) => Blocked,
                        (Policy::Paused, _, _, _) => Search,
                        (Policy::Smart, Public, _, true) => Cloud,
                        (_, _, true, _) => Local,
                        (Policy::Review, Public | Personal, false, true) => Review,
                        _ => Search,
                    };
                    assert_eq!(route, expected, "{policy:?}, {privacy:?}, {local}, {cloud}");
                }
            }
            assert_eq!(
                permits_cloud(policy, privacy, false),
                policy == Policy::Smart && privacy == Public
            );
            assert_eq!(
                permits_cloud(policy, privacy, true),
                matches!(policy, Policy::Smart | Policy::Review) && privacy <= Personal
            );
        }
    }
}

#[test]
fn issue_rechecks_actual_text_and_rejects_incomplete_identities() {
    let issue = |reviewed, destination, prompt, excerpt| {
        Permit::issue(
            Policy::Smart,
            Public,
            reviewed,
            1,
            destination,
            prompt,
            excerpt,
        )
    };
    assert!(issue(false, "account", "Explain gravity", "").is_some());
    assert!(issue(false, "account", "Explain gravity", "Explain gravity").is_none());
    assert!(issue(false, "account", "My appointment", "").is_none());
    assert!(issue(true, "account", "When?", "Friday").is_some());
    assert!(issue(true, "account", "When?", "My therapist").is_none());
    assert!(issue(true, "account", "My password", "").is_none());
    assert!(issue(true, "account", " ", "Friday").is_none());
    for invalid in ["", "  ", " account", "account\0"] {
        assert!(issue(true, invalid, "When?", "Friday").is_none());
    }
    assert!(
        Permit::issue(
            Policy::Review,
            Sensitive,
            true,
            1,
            "account",
            "Explain gravity",
            ""
        )
        .is_none()
    );
}

#[test]
fn noai_restricts_a_note_as_a_hashtag_or_as_a_tag_property() {
    for text in [
        "Plan #noai",
        "Plan #NoAI",
        "---\ntags: [journal, noai]\n---\nPlan",
        "---\ntags:\n  - journal\n  - noai\n---\nPlan",
        "---\ntag: noai\n---\nPlan",
        "---\ntags:\n  - \"noai\"\n---\nPlan",
    ] {
        assert_eq!(classify(text), Restricted, "{text}");
    }
    for text in ["I said noai to them", "My tags are fun and noai is one"] {
        assert_eq!(classify(text), Personal, "{text}");
    }
}
