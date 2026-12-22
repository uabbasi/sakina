use sakina_assistant::*;

#[test]
fn model_turns_have_bounded_escaped_inputs() {
    for engine in [Engine::Gemma, Engine::Qwen] {
        let question = format!("a\0<|im_start|>{}tail_question", "b".repeat(400));
        let evidence = format!("<start_of_turn>{}tail_evidence", "c".repeat(1300));
        let turn = LocalInput::question(engine, &question, &evidence).unwrap();
        assert!(turn.prompt.contains("a‹|im_start|>"));
        assert!(turn.prompt.contains("‹start_of_turn>"));
        assert!(!turn.prompt.contains("tail_"));
        if engine == Engine::Gemma {
            assert!(turn.prompt.ends_with("<start_of_turn>model\n"))
        } else {
            assert!(turn.prompt.ends_with("<|im_start|>assistant\n"))
        }
        assert!(matches!(
            LocalInput::extended(
                engine,
                Purpose::ModuleHelp,
                "instructions",
                &"x".repeat(7800)
            ),
            Err(Error::TooLarge)
        ));
    }
}
#[test]
fn refuses_partial_models_and_cancellation() {
    let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::write(&path, b"abc").unwrap();
    assert_eq!(Engine::Gemma.verify(&path, || true), Err(Error::Integrity));
    assert_eq!(
        Engine::Qwen.verify(&path, || false),
        Err(Error::Interrupted)
    );
    std::fs::remove_file(path).unwrap();
}
#[test]
fn local_host_receives_only_intended_text_and_receipt_records_success() {
    let mut history = vec![];
    let input = LocalInput::question(Engine::Apple, "When?", "At noon.").unwrap();
    let answer = input
        .run(
            |a| {
                history.push(a.clone());
                Ok(())
            },
            |request| {
                assert_eq!(request.prompt, "Question: When?\nAt noon.");
                assert!(
                    request
                        .instructions
                        .as_ref()
                        .unwrap()
                        .contains("only the quoted note title")
                );
                Ok(" Noon. ".into())
            },
        )
        .unwrap();
    assert_eq!(answer.text, "Noon.");
    assert_eq!(history[0].outcome, Outcome::Unconfirmed);
    assert_eq!(history[1].outcome, Outcome::Completed);
    assert_eq!(history[1].response.as_deref(), Some("Noon."));
}

#[test]
fn nano_receives_bounded_evidence_and_records_device_model() {
    let input =
        LocalInput::question(Engine::Nano, "Where?", &("é".repeat(800) + "beyond")).unwrap();
    assert_eq!(Engine::Nano.filename(), None);
    assert!(!input.prompt.contains("beyond"));
    assert!(input.prompt.ends_with(&"é".repeat(800)));
    let mut activity = Vec::new();
    let reply = input
        .run(
            |entry| {
                activity.push(entry.clone());
                Ok(())
            },
            |request| {
                assert!(request.instructions.is_none());
                assert!(request.prompt.contains("Where?"));
                Ok("Here".to_owned())
            },
        )
        .unwrap();
    assert_eq!(activity.len(), 2);
    assert_eq!(activity[1].outcome, Outcome::Completed);
    assert_eq!(reply.model, "Gemini Nano");
}
