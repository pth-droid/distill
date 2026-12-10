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
    assert!(screen_read::picture_settings(&saved).ask_before_send);
    for (body, field) in [
        (json!({"picture_provider": 5}), "body.picture_provider"),
        (json!({"picture_provider": "Not An Id"}), "body.picture_provider"),
        (json!({"picture_ask_before_send": "no"}), "body.picture_ask_before_send"),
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

/// A provider that cannot read pictures cannot be chosen; a Claude API connection can. Choosing a provider
/// puts the question back on, and an unrelated save never changes the choice.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_provider_that_can_read_pictures_can_be_chosen_and_a_new_choice_asks_again() {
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
    assert_eq!(value["preferences"]["picture_ask_before_send"], true);
    // The owner ticks "do not ask again" (the Settings switch is the same field), then saves something else.
    let (status, _) = put_settings(&library, json!({"picture_ask_before_send": false})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, value) = put_settings(&library, json!({"knowledge_level": "advanced"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["preferences"]["picture_provider"], "my_claude");
    assert_eq!(value["preferences"]["picture_ask_before_send"], false);
    // A new choice (here: off) never inherits the tick.
    let (status, value) = put_settings(&library, json!({"picture_provider": "off"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["preferences"]["picture_ask_before_send"], true);
    // A saved choice that can no longer read pictures does not block an unrelated save.
    let (status, _) = put_settings(&library, json!({"picture_provider": "my_claude"})).await;
    assert_eq!(status, StatusCode::OK);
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

/// The yes and the no on the picture card go through the approve route; the tick is stored only with a yes;
/// nothing else can be sent with the answer; the audio card still needs its yes.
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
        json!({"approved": true, "dont_ask_again": "yes"}),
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
    assert_eq!(saved_settings(&library).await["picture_ask_before_send"], false);
    // A second answer finds the job no longer waiting.
    let (status, _) = answer(&library, &id, as_seen(&card, json!({"approved": true}))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A no: the job goes on, the card is marked declined, and the tick is ignored.
    put_settings(&library, json!({"picture_ask_before_send": true})).await;
    let id = card_job(&library, "awaiting_approval", card.clone()).await;
    let (status, value) = answer(&library, &id, as_seen(&card, json!({"approved": false, "dont_ask_again": true}))).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["state"], "queued");
    assert_eq!(value["approval"]["declined"], true);
    assert_eq!(value["approval"]["approved"], false);
    assert_eq!(saved_settings(&library).await["picture_ask_before_send"], true);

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

// ---- The tick stands for one provider, one model and one address (review finding S1) ----

fn claude_target() -> Value {
    json!({"provider": "my_claude", "model": "claude-haiku-5-5", "endpoint": "https://api.anthropic.com/v1"})
}

async fn edit_my_claude(library: &Library, model: &str, endpoint: &str) -> StatusCode {
    let body = json!({"name": "My Claude", "endpoint": endpoint, "model": model, "protocol": "anthropic"});
    edit_connection(State(library.state.clone()), RoutePath("my_claude".into()), Json(body)).await.status()
}

/// The tick is recorded for the target it is given for. A save that changes the chosen provider, model or
/// address (Settings or the connection editor) puts the question back on and drops the record; any other
/// save leaves both; a client cannot write the record.
#[tokio::test(flavor = "multi_thread")]
async fn the_tick_is_recorded_for_its_target_and_a_change_of_that_target_asks_again() {
    let library = library().await;
    put_settings(&library, claude_and_gateway_connections()).await;
    let (status, value) = put_settings(&library, json!({"picture_provider": "my_claude"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(saved_settings(&library).await["picture_ask_before_send"], true);

    // The switch is turned off: recorded for the connection as it is now.
    let (status, _) = put_settings(&library, json!({"picture_ask_before_send": false})).await;
    assert_eq!(status, StatusCode::OK);
    let saved = saved_settings(&library).await;
    assert_eq!((saved["picture_ask_before_send"].clone(), saved["picture_ask_given_for"].clone()), (json!(false), claude_target()));
    // A save of something else, or of another connection, leaves both.
    put_settings(&library, json!({"knowledge_level": "advanced"})).await;
    let mut gateway = claude_and_gateway_connections();
    gateway["api_connections"]["gateway"]["model"] = json!("other-model");
    assert_eq!(put_settings(&library, gateway).await.0, StatusCode::OK);
    let saved = saved_settings(&library).await;
    assert_eq!((saved["picture_ask_before_send"].clone(), saved["picture_ask_given_for"].clone()), (json!(false), claude_target()));
    // Settings: another model of the chosen connection puts the question back on.
    let mut changed = claude_and_gateway_connections();
    changed["api_connections"]["my_claude"]["model"] = json!("claude-sonnet-5-5");
    assert_eq!(put_settings(&library, changed).await.0, StatusCode::OK);
    let saved = saved_settings(&library).await;
    assert_eq!((saved["picture_ask_before_send"].clone(), saved["picture_ask_given_for"].clone()), (json!(true), Value::Null));
    // Given again, for the new model; the connection editor then changes the model and the address.
    put_settings(&library, json!({"picture_ask_before_send": false})).await;
    assert_eq!(saved_settings(&library).await["picture_ask_given_for"]["model"], "claude-sonnet-5-5");
    assert_eq!(edit_my_claude(&library, "claude-sonnet-5-5", "https://api.anthropic.com/v1").await, StatusCode::OK);
    assert_eq!(saved_settings(&library).await["picture_ask_before_send"], false, "the same connection saved again");
    assert_eq!(edit_my_claude(&library, "claude-haiku-5-5", "https://api.anthropic.com/v1").await, StatusCode::OK);
    let saved = saved_settings(&library).await;
    assert_eq!((saved["picture_ask_before_send"].clone(), saved["picture_ask_given_for"].clone()), (json!(true), Value::Null), "the editor changed the model");
    put_settings(&library, json!({"picture_ask_before_send": false})).await;
    assert_eq!(edit_my_claude(&library, "claude-haiku-5-5", "https://api.anthropic.com/v2").await, StatusCode::OK);
    let saved = saved_settings(&library).await;
    assert_eq!((saved["picture_ask_before_send"].clone(), saved["picture_ask_given_for"].clone()), (json!(true), Value::Null), "the editor changed the address");

    // Turning the switch off and choosing the provider in one save: given for the new choice.
    put_settings(&library, json!({"picture_provider": "off"})).await;
    let (status, _) = put_settings(&library, json!({"picture_provider": "my_claude", "picture_ask_before_send": false})).await;
    assert_eq!(status, StatusCode::OK);
    let saved = saved_settings(&library).await;
    assert_eq!(saved["picture_ask_given_for"], json!({"provider": "my_claude", "model": "claude-haiku-5-5", "endpoint": "https://api.anthropic.com/v2"}));
    // Turning the question on drops the record; a client cannot write the record itself.
    put_settings(&library, json!({"picture_ask_before_send": true})).await;
    assert_eq!(saved_settings(&library).await["picture_ask_given_for"], Value::Null);
    let (status, value) = put_settings(&library, json!({"picture_ask_given_for": claude_target()})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
    assert!(value["fields"].as_array().unwrap().iter().any(|item| item == "body.picture_ask_given_for"), "{value}");
}

/// What the gate does with what the routes store: the whole way from the switch to the card.
#[tokio::test(flavor = "multi_thread")]
async fn a_tick_saved_in_settings_stops_standing_when_the_model_is_changed() {
    let library = library().await;
    put_settings(&library, claude_and_gateway_connections()).await;
    put_settings(&library, json!({"picture_provider": "my_claude"})).await;
    put_settings(&library, json!({"picture_ask_before_send": false})).await;
    let target = |settings: &Map<String, Value>| {
        let picture = screen_read::picture_settings(settings);
        let model = settings["api_connections"]["my_claude"]["model"].as_str().unwrap().to_string();
        let target = screen_read::Target { provider: "my_claude".into(), label: "My Claude".into(), model, endpoint: "https://api.anthropic.com/v1".into() };
        (picture.must_ask_for(&target), picture)
    };
    let (asks, _) = target(&saved_settings(&library).await);
    assert!(!asks, "the tick stands for the connection it was given for");
    let mut changed = claude_and_gateway_connections();
    changed["api_connections"]["my_claude"]["model"] = json!("claude-sonnet-5-5");
    put_settings(&library, changed).await;
    let (asks, picture) = target(&saved_settings(&library).await);
    assert!(asks && picture.ask_before_send);
}

// ---- A card answer names the card it answers (review finding S3) ----

/// An answer that does not carry the card as shown, or carries another card, is refused and the job keeps
/// waiting for the card it has now. Nothing is stored (not even the tick) and the refusal shows the current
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
    // number of frames. A yes and a no are refused alike, with the tick or without.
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
    assert!(!saved_settings(&library).await.contains_key("picture_ask_before_send"), "a refused answer stored the tick");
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
