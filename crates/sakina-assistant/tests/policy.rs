use sakina_assistant::*;
#[test]
fn only_a_reviewed_question_leaves_the_device_until_smart_is_chosen() {
    assert_eq!(Preferences::default().route, Route::Local);
    for route in [Route::LocalFirst, Route::Subscription] {
        assert!(route.permits(Consent::Reviewed));
        assert!(!route.permits(Consent::Preference));
    }
    assert!(!Route::Paused.allows_cloud());
    assert!(!Route::Local.permits(Consent::Reviewed));
}
#[test]
fn preview_is_exact_and_an_excerpt_cannot_expand_access() {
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
    let prompt = reviewed_input("When?", selected);
    assert!(prompt.ends_with("Question\nWhen?\n\nQuoted passage\nCafé opens at noon."));
    assert!(!prompt.contains("Private"));
}
