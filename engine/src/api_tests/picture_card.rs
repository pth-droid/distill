//! Task F3: the picture settings and the answer on the picture card, through the real handlers on a fresh
//! temporary library (the same style as the parent module). No test here reads the credential store.

use super::*;

fn claude_and_gateway_connections() -> Value {
    json!({"api_connections": {
        "my_claude": {"name": "My Claude", "endpoint": "https://api.anthropic.com/v1", "model": "claude-haiku-5-5", "protocol": "anthropic"},
        "gateway": {"name": "Gateway", "endpoint": "https://gateway.example.com/v1", "model": "any-model", "protocol": "openai"}
    }})
}

/// Off by default: the default settings hold no picture key, so a library that never touched the setting is
/// exactly what it was. The values that are sent are checked like every other preference.
#[tokio::test(flavor = "multi_thread")]
async fn the_picture_settings_are_absent_by_default_and_validated() {
    let library = library().await;
    let saved = saved_settings(&library).await;
    assert!(
        !saved.contains_key("picture_provider")
            && !saved.contains_key("picture_ask_before_send")
            && !saved.contains_key("picture_price")
    );
    assert_eq!(screen_read::picture_settings(&saved).provider, None);
    for (body, field) in [
        (json!({"picture_provider": 5}), "body.picture_provider"),
        (json!({"picture_provider": "Not An Id"}), "body.picture_provider"),
        (json!({"picture_price": {"provider": "x"}}), "body.picture_price"),
        (
            json!({"picture_price": {"provider": "x", "model": "m", "input_per_million": -1, "output_per_million": 1}}),
            "body.picture_price",
        ),
        (
            json!({"picture_price": {"provider": "x", "model": "m", "input_per_million": 1, "output_per_million": 1, "extra": 1}}),
            "body.picture_price",
        ),
    ] {
        let (status, value) = put_settings(&library, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(value["fields"].as_array().unwrap().iter().any(|item| item == field), "{body}: {value}");
    }
    assert_eq!(saved_settings(&library).await, saved, "a refused change saved something");
    let (status, _) = put_settings(&library, json!({"picture_provider": "off"})).await;
    assert_eq!(status, StatusCode::OK);
}

/// A provider that cannot read pictures cannot be chosen; a Claude API connection can. An unrelated save never changes the choice.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_provider_that_can_read_pictures_can_be_chosen() {
    let library = library().await;
    let (status, _) = put_settings(&library, claude_and_gateway_connections()).await;
    assert_eq!(status, StatusCode::OK);
    let before = saved_settings(&library).await;
    for refused in ["codex", "claude_code", "gateway", "nope"] {
        let (status, value) = put_settings(&library, json!({"picture_provider": refused})).await;
        assert_eq!(status, StatusCode::CONFLICT, "{refused}: {value}");
        assert!(value["detail"].as_str().unwrap().contains("cannot read pictures"), "{value}");
    }
    assert_eq!(saved_settings(&library).await, before, "a refused choice saved something");
    let (status, value) = put_settings(&library, json!({"picture_provider": "my_claude"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["preferences"]["picture_provider"], "my_claude");
    let (status, value) = put_settings(&library, json!({"knowledge_level": "advanced"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["preferences"]["picture_provider"], "my_claude");
    // A saved choice that can no longer read pictures does not block an unrelated save.
    let mut changed = claude_and_gateway_connections();
    changed["api_connections"]["my_claude"]["model"] = json!("other-model");
    let (status, value) = put_settings(&library, changed).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["preferences"]["picture_provider"], "my_claude");
}

async fn card_job(library: &Library, state: &str, approval: Value) -> String {
    let pool = library.state.pool().unwrap();
    let id = create_job_row(&pool, &json!({"kind": "screen_read_test"}), state).await.unwrap();
    sqlx::query("UPDATE jobs SET approval=? WHERE id=?")
        .bind(approval.to_string())
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    id
}

async fn answer(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(approve_job(State(library.state.clone()), RoutePath(id.to_string()), Json(body)).await).await
}

/// The card as the person saw it: what an answer carries back (provider, model, frames) beside the yes or no.
fn as_seen(card: &Value, mut body: Value) -> Value {
    for key in ["provider", "model", "frames"] {
        body[key] = card[key].clone();
    }
    body
}

/// The yes and the no on the picture card go through the approve route; nothing else can be sent with the answer; the audio card still needs its yes.
#[tokio::test(flavor = "multi_thread")]
async fn the_picture_card_is_answered_through_the_approve_route() {
    let library = library().await;
    let target = screen_read::Target {
        provider: "my_claude".into(),
        label: "My Claude".into(),
        model: "claude-haiku-5-5".into(),
        endpoint: "https://api.anthropic.com/v1".into(),
    };
    let card = screen_read::card("job", &target, 12, None);
    let id = card_job(&library, "awaiting_approval", card.clone()).await;
    // Extra fields are refused: this route cannot confirm audio, a free account or a price.
    for body in [
        json!({"approved": true, "paid_usage_approved": true}),
        json!({"approved": true, "free_account_confirmed": true}),
    ]
    .map(|body| as_seen(&card, body))
    {
        let (status, _) = answer(&library, &id, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(job_row(&library.state.pool().unwrap(), &id).await.unwrap().unwrap()["state"], "awaiting_approval");
    let (status, value) = answer(&library, &id, as_seen(&card, json!({"approved": true, "dont_ask_again": true}))).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["state"], "queued");
    assert_eq!(value["approval"]["approved"], true);
    assert!(!saved_settings(&library).await.contains_key("picture_ask_before_send"), "an old page's tick is ignored");
    // A second answer finds the job no longer waiting.
    let (status, _) = answer(&library, &id, as_seen(&card, json!({"approved": true}))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A no: the job goes on and the card is marked declined.
    let id = card_job(&library, "awaiting_approval", card.clone()).await;
    let (status, value) = answer(&library, &id, as_seen(&card, json!({"approved": false, "dont_ask_again": true}))).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["state"], "queued");
    assert_eq!(value["approval"]["declined"], true);
    assert_eq!(value["approval"]["approved"], false);

    // The audio card is unchanged: a no is still an invalid body, and a yes still needs its confirmations.
    let audio = json!({"approved": false, "job_id": "x", "source": "abc", "provider": "soniox", "free_only": false});
    let id = card_job(&library, "awaiting_approval", audio).await;
    let (status, _) = answer(&library, &id, json!({"approved": false})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, value) = answer(&library, &id, json!({"approved": true})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["detail"], "Approve paid transcription before continuing.");
    // A job that waits on nothing refuses both answers.
    let idle = card_job(&library, "running", Value::Null).await;
    assert_eq!(answer(&library, &idle, json!({"approved": false})).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer(&library, &idle, json!({"approved": true})).await.0, StatusCode::CONFLICT);
}

// ---- The removed option "ask before sending pictures" ----

/// A library that saved the option, and an older page that still posts it, cause no error: the two keys are
/// accepted with any value, store nothing and change nothing. A job's preferences accept them the same way.
#[tokio::test(flavor = "multi_thread")]
async fn the_removed_ask_option_is_accepted_and_ignored() {
    let library = library().await;
    for value in [json!(true), json!(false), Value::Null, json!("no"), json!({"provider": "my_claude"})] {
        let body = json!({"picture_ask_before_send": value.clone(), "picture_ask_given_for": value.clone(), "knowledge_level": "advanced"});
        let (status, answer) = put_settings(&library, body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}: {answer}");
        assert!(preferences_value(&body).is_ok(), "{body}");
    }
    let saved = saved_settings(&library).await;
    assert!(!saved.contains_key("picture_ask_before_send") && !saved.contains_key("picture_ask_given_for"), "{saved:?}");
    assert_eq!(saved["knowledge_level"], "advanced");
}

// ---- A card answer names the card it answers (review finding S3) ----

/// An answer that does not carry the card as shown, or carries another card, is refused and the job keeps
/// waiting for the card it has now. Nothing is stored and the refusal shows the current
/// card, so the person can answer that one.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_for_another_card_is_refused_and_the_job_keeps_waiting() {
    let library = library().await;
    let target = screen_read::Target {
        provider: "my_claude".into(),
        label: "My Claude".into(),
        model: "claude-haiku-5-5".into(),
        endpoint: "https://api.anthropic.com/v1".into(),
    };
    let card = screen_read::card("job", &target, 12, None);
    let id = card_job(&library, "awaiting_approval", card.clone()).await;
    let waiting = |value: Value| value["state"] == "awaiting_approval" && value["approval"]["approved"] == false && value["approval"]["declined"] == false;
    let pool = library.state.pool().unwrap();
    // The card the person saw is not the card the job holds now: another provider, another model, another
    // number of frames. A yes and a no are refused alike.
    for (what, seen) in [
        ("provider", json!({"provider": "other", "model": "claude-haiku-5-5", "frames": 12})),
        ("model", json!({"provider": "my_claude", "model": "claude-sonnet-5-5", "frames": 12})),
        ("frames", json!({"provider": "my_claude", "model": "claude-haiku-5-5", "frames": 40})),
        ("fewer frames", json!({"provider": "my_claude", "model": "claude-haiku-5-5", "frames": 3})),
    ] {
        for approved in [true, false] {
            let mut body = seen.clone();
            body["approved"] = json!(approved);
            body["dont_ask_again"] = json!(true);
            let (status, value) = answer(&library, &id, body).await;
            assert_eq!(status, StatusCode::CONFLICT, "{what} {approved}: {value}");
            assert!(value["detail"].as_str().unwrap().contains("changed"), "{what}: {value}");
            assert_eq!(value["approval"]["frames"], 12, "{what}: the refusal shows the card the job holds now");
            assert!(waiting(job_row(&pool, &id).await.unwrap().unwrap()), "{what} {approved}: the job stopped waiting");
        }
    }
    // An answer without the card's identity, or with a malformed one, is an invalid body.
    for body in [
        json!({"approved": true}),
        json!({"approved": true, "provider": "my_claude", "model": "claude-haiku-5-5"}),
        json!({"approved": true, "provider": "my_claude", "frames": 12}),
        json!({"approved": true, "model": "claude-haiku-5-5", "frames": 12}),
        json!({"approved": true, "provider": 5, "model": "claude-haiku-5-5", "frames": 12}),
        json!({"approved": true, "provider": "my_claude", "model": null, "frames": 12}),
        json!({"approved": true, "provider": "my_claude", "model": "claude-haiku-5-5", "frames": "12"}),
        json!({"approved": true, "provider": "my_claude", "model": "claude-haiku-5-5", "frames": -1}),
        json!({"approved": false}),
    ] {
        let (status, value) = answer(&library, &id, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {value}");
        assert!(waiting(job_row(&pool, &id).await.unwrap().unwrap()), "{body}");
    }
    // The job's card changed after it was shown (the worker asked again with another number of frames): the
    // old numbers no longer match, the new ones do.
    let newer = screen_read::card("job", &target, 7, None);
    sqlx::query("UPDATE jobs SET approval=? WHERE id=?").bind(newer.to_string()).bind(&id).execute(&pool).await.unwrap();
    let (status, value) = answer(&library, &id, as_seen(&card, json!({"approved": true}))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    assert_eq!(value["approval"]["frames"], 7);
    let (status, value) = answer(&library, &id, as_seen(&newer, json!({"approved": true, "dont_ask_again": true}))).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["state"], "queued");
    assert_eq!(value["approval"]["approved"], true);
    assert_eq!(value["approval"]["frames"], 7);
}
