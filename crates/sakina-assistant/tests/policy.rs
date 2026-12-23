use sakina_assistant::*;
#[test]
fn migration_never_silently_enables_unreviewed_sending() {
    let old = Preferences::migrate("OpenAI", "Gemma", "", true);
    assert_eq!(old.engine, Engine::Gemma);
    assert_eq!(old.route, Route::LocalFirst);
    assert!(old.route.permits(Consent::Reviewed));
    assert!(!old.route.permits(Consent::Preference));
    for previous in ["No AI", "Passages only"] {
        assert_eq!(
            Preferences::migrate(previous, "", "", true).route,
            Route::Paused
        );
    }
    for previous in ["", "Other"] {
        assert_eq!(
            Preferences::migrate(previous, "", "", true),
            Preferences::default()
        );
    }
    assert_eq!(
        Preferences::migrate("Qwen", "", "", true).engine,
        Engine::Qwen
    );
}
#[test]
fn automatic_work_stays_local() {
    let mut p = Preferences::migrate("OpenAI", "Qwen", "Use my ChatGPT", true);
    // Legacy cloud preference is review-only until the owner opts into Smart.
    assert_eq!(p.mode(Purpose::Question), Mode::Local(Engine::Qwen));
    assert!(!p.route.permits(Consent::Preference));
    assert_eq!(p.mode(Purpose::Welcome), Mode::Local(Engine::Qwen));
    assert_eq!(p.mode(Purpose::Summary), Mode::Local(Engine::Qwen));
    p.automatic_summaries = false;
    assert_eq!(p.mode(Purpose::Summary), Mode::Passages);
    p.route = Route::Paused;
    assert_eq!(p.mode(Purpose::Welcome), Mode::Passages);
    assert!(!p.route.allows_cloud());
    assert!(!Route::Local.permits(Consent::Reviewed));
}
#[test]
fn preview_is_exact_and_shortening_cannot_expand_access() {
    let original = evidence("Plans", "Café opens at noon. Private detail.");
    assert_eq!(
        original,
        "Note title: Plans\nPassage: Café opens at noon. Private detail."
    );
    let selected = "Café opens at noon.";
    assert!(valid_excerpt(selected, &original));
    for candidate in ["", " ", "Cafe\u{301} opens", "opens detail", "Café\0"] {
        assert!(!valid_excerpt(candidate, &original));
    }
    assert_eq!(shorter("  noon. ", selected), Some("noon."));
    assert_eq!(shorter(&original, selected), None);
    let prompt = reviewed_input("When?", selected);
    assert!(prompt.ends_with("Question\nWhen?\n\nQuoted passage\nCafé opens at noon."));
    assert!(!prompt.contains("Private"));
}
