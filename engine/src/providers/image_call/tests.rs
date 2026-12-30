//! Tests of the picture call of Gemini and the OpenAI-compatible services (part B of change `local-sources-r2`). Every
//! service is a local stand-in (`test_image_service`): no real key, service or network is used. The key is given by the
//! test (`tool_seam::place_key`), never read from the credential store.

use super::*;
use crate::test_image_service::{gemini_picture, openai_picture, Reply, Service};
use crate::test_pictures::png;

const PROMPT: &str = "FIXED INSTRUCTION\n\nPurpose: a picture.\nText of the place (data, a JSON string): \"Savings grow.\"\nMake the picture now.";

fn connection(protocol: &str, endpoint: &str, model: &str) -> Value {
    json!({"name": "Test service", "endpoint": endpoint, "model": model, "protocol": protocol})
}

fn provider(connection: &Value) -> Provider {
    make_provider(&json!({"provider": "api_img", "api_connections": {"api_img": connection}}), None).unwrap()
}

fn limits() -> PictureLimits {
    PictureLimits { timeout: Duration::from_secs(30), max_answer_bytes: 64 * 1024 }
}

async fn call(connection: &Value, key: Option<&str>) -> (Result<ImageReply, ProviderError>, bool) {
    let _key = key.map(|key| tool_seam::place_key("api_img", key));
    let sent = AtomicBool::new(false);
    let result = provider(connection).image_call(PROMPT, &limits(), &sent).await;
    (result, sent.load(Ordering::SeqCst))
}

// ---- Gemini ----

#[tokio::test]
async fn a_gemini_call_sends_the_prompt_with_the_key_in_a_header_and_returns_the_picture() {
    let picture = png(300, 300, 1);
    let service = Service::always(Reply::json(gemini_picture(&picture, "image/png"))).await;
    let connection = connection("gemini", &format!("{}/v1beta", service.endpoint), "models/gemini-img");
    let (result, sent) = call(&connection, Some("test-key-gem")).await;
    let reply = result.unwrap();
    assert!(sent);
    assert_eq!(reply.bytes, picture);
    assert_eq!(reply.model, "gemini-test-001");
    assert_eq!(reply.usage, json!({"input_tokens": 120, "output_tokens": 1290, "total_tokens": 1410}));
    let seen = service.seen();
    assert_eq!(seen.len(), 1, "one call for one picture");
    let request = &seen[0];
    assert_eq!((request.method.as_str(), request.path.as_str()), ("POST", "/v1beta/models/gemini-img:generateContent"));
    assert_eq!(request.header("x-goog-api-key").as_deref(), Some("test-key-gem"));
    assert!(request.header("authorization").is_none());
    // The key is in the header only: not in the address, not in the body.
    assert!(!request.path.contains("test-key") && !String::from_utf8_lossy(&request.body).contains("test-key"));
    let body = request.json();
    assert_eq!(body["contents"], json!([{"role": "user", "parts": [{"text": PROMPT}]}]), "the prompt is the whole message, unchanged");
    assert_eq!(body["generationConfig"], json!({"responseModalities": ["TEXT", "IMAGE"]}));
    assert_eq!(body["store"], json!(false));
    assert!(body.get("systemInstruction").is_none() && body.get("model").is_none());
}

#[tokio::test]
async fn a_gemini_call_names_the_thinking_level_of_the_connection_when_it_has_one() {
    let service = Service::always(Reply::json(gemini_picture(&png(300, 300, 1), "image/png"))).await;
    let mut connection = connection("gemini", &service.endpoint, "gemini-img");
    connection["picture_thinking"] = json!("high");
    call(&connection, Some("k")).await.0.unwrap();
    assert_eq!(service.seen()[0].json()["generationConfig"], json!({"responseModalities": ["TEXT", "IMAGE"], "thinkingConfig": {"thinkingLevel": "high"}}));
}

#[tokio::test]
async fn a_gemini_picture_in_a_jpeg_or_in_the_older_field_names_is_read_too() {
    let jpeg = crate::test_pictures::slide_jpeg(320, 256, 2, &[], b"");
    // A draft of a thinking model comes first and is passed over.
    let draft = crate::renderer::base64(&png(320, 256, 9));
    let reply = json!({"candidates": [{"content": {"parts": [{"thought": true, "inlineData": {"mimeType": "image/png", "data": draft}}, {"inline_data": {"mime_type": "image/jpeg", "data": crate::renderer::base64(&jpeg)}}]}, "finishReason": "STOP"}]});
    let service = Service::always(Reply::json(reply)).await;
    let (result, _) = call(&connection("gemini", &service.endpoint, "gemini-img"), Some("k")).await;
    let reply = result.unwrap();
    assert_eq!(reply.bytes, jpeg);
    assert_eq!(reply.model, "gemini-img", "no model version in the reply: the model of the connection");
    assert_eq!(reply.usage, json!({}));
}

#[tokio::test]
async fn a_gemini_reply_with_no_picture_is_an_error_that_says_why() {
    for (name, reply, code, text) in [
        ("only words", json!({"candidates": [{"content": {"parts": [{"text": "I cannot do that."}]}, "finishReason": "STOP"}]}), "no_picture", "did not send a picture"),
        ("no candidate", json!({"candidates": []}), "no_picture", "did not send a picture"),
        ("a blocked prompt", json!({"promptFeedback": {"blockReason": "SAFETY"}}), "provider_failed", "blocked this request (SAFETY)"),
        ("a safety stop", json!({"candidates": [{"finishReason": "IMAGE_SAFETY"}]}), "provider_failed", "stopped the picture (IMAGE_SAFETY)"),
        ("data that is not base64", json!({"candidates": [{"content": {"parts": [{"inlineData": {"mimeType": "image/png", "data": "%%%not base64%%%"}}]}}]}), "invalid_output", "not a valid picture"),
        ("a mime type of no picture", json!({"candidates": [{"content": {"parts": [{"inlineData": {"mimeType": "text/html", "data": "AAAA"}}]}}]}), "no_picture", "did not send a picture"),
    ] {
        let service = Service::always(Reply::json(reply)).await;
        let (result, sent) = call(&connection("gemini", &service.endpoint, "gemini-img"), Some("k")).await;
        let error = result.err().unwrap_or_else(|| panic!("{name}: an error"));
        assert_eq!(error.code, code, "{name}");
        assert!(error.message.contains(text), "{name}: {}", error.message);
        assert!(sent, "{name}: the request was handed to the service");
        assert_eq!(service.seen().len(), 1, "{name}: no second request");
    }
}

// ---- OpenAI compatible ----

#[tokio::test]
async fn an_openai_compatible_call_asks_the_images_address_with_a_bearer_key_and_returns_the_picture() {
    let picture = png(512, 288, 3);
    for (endpoint_tail, model, extra) in [("/v1", "gpt-image-1", false), ("/v1/chat/completions", "gpt-image-1", false), ("/v1/images/generations", "gpt-image-1", false), ("/v1", "dall-e-3", true)] {
        let service = Service::always(Reply::json(openai_picture(&picture))).await;
        let (result, sent) = call(&connection("openai", &format!("{}{endpoint_tail}", service.endpoint), model), Some("test-key-oai")).await;
        let reply = result.unwrap_or_else(|error| panic!("{endpoint_tail}: {error}"));
        assert!(sent);
        assert_eq!(reply.bytes, picture);
        assert_eq!(reply.model, model);
        assert_eq!(reply.usage, json!({"input_tokens": 50, "output_tokens": 1056, "total_tokens": 1106}));
        let seen = service.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].method.as_str(), seen[0].path.as_str()), ("POST", "/v1/images/generations"), "{endpoint_tail}");
        assert_eq!(seen[0].header("authorization").as_deref(), Some("Bearer test-key-oai"));
        assert!(!String::from_utf8_lossy(&seen[0].body).contains("test-key"));
        let body = seen[0].json();
        let mut expected = json!({"model": model, "prompt": PROMPT, "n": 1});
        if extra {
            expected["response_format"] = json!("b64_json");
        }
        assert_eq!(body, expected, "{endpoint_tail} {model}");
    }
}

#[tokio::test]
async fn an_openai_compatible_reply_that_holds_a_link_instead_of_the_picture_is_never_followed() {
    let other = Service::always(Reply::raw(b"not fetched")).await;
    let reply = json!({"data": [{"url": format!("{}/picture.png", other.endpoint)}]});
    let service = Service::always(Reply::json(reply)).await;
    let (result, _) = call(&connection("openai", &format!("{}/v1", service.endpoint), "image-model"), Some("k")).await;
    let error = result.err().expect("an error");
    assert_eq!(error.code, "invalid_output");
    assert!(error.message.contains("link"), "{}", error.message);
    assert!(other.seen().is_empty(), "the link was fetched");
    assert_eq!(service.seen().len(), 1);
    // A reply with no picture and no link, or a body that is not JSON, is an error as well.
    for body in [json!({"data": []}), json!({"error": {"message": "x"}}), json!({"data": [{"b64_json": "%%%"}]})] {
        let service = Service::always(Reply::json(body.clone())).await;
        let (result, _) = call(&connection("openai", &service.endpoint, "image-model"), Some("k")).await;
        assert!(result.is_err(), "{body}");
    }
    let service = Service::always(Reply::raw(b"<html>nope</html>")).await;
    let (result, _) = call(&connection("openai", &service.endpoint, "image-model"), Some("k")).await;
    assert_eq!(result.err().unwrap().code, "invalid_output");
}

// ---- What goes wrong ----

#[tokio::test]
async fn an_error_of_the_service_is_an_error_with_a_message_of_the_app_and_no_second_request() {
    for (status, code) in [(401, "authentication"), (403, "authentication"), (402, "authentication"), (429, "quota"), (500, "temporary"), (503, "temporary"), (400, "provider_failed")] {
        for protocol in ["gemini", "openai"] {
            let service = Service::always(Reply::status(status)).await;
            let (result, sent) = call(&connection(protocol, &service.endpoint, "image-model"), Some("test-key-secret")).await;
            let error = result.err().expect("an error");
            assert_eq!(error.code, code, "{protocol} {status}");
            assert!(sent, "{protocol} {status}: the request was handed to the service");
            assert_eq!(service.seen().len(), 1, "{protocol} {status}: a paid request is never repeated by the app");
            // No key and no word of the reply in what a person or a log reads.
            let text = format!("{error:?}");
            assert!(!text.contains("test-key-secret"), "{text}");
        }
    }
}

#[tokio::test]
async fn nothing_is_sent_without_a_key_an_address_a_model_or_for_another_protocol() {
    let service = Service::always(Reply::json(openai_picture(&png(256, 256, 1)))).await;
    for (name, connection, key, code) in [
        ("no key", connection("openai", &service.endpoint, "m"), None, "authentication"),
        ("no model", connection("openai", &service.endpoint, ""), Some("k"), "configuration"),
        ("no address", connection("openai", "", "m"), Some("k"), "configuration"),
        ("a bad address", connection("openai", "ftp://example.com", "m"), Some("k"), "configuration"),
        ("a remote address with no TLS", connection("openai", "http://images.example.com/v1", "m"), Some("k"), "configuration"),
        ("an unsafe model name for Gemini", connection("gemini", &service.endpoint, "../other"), Some("k"), "configuration"),
        ("the Anthropic protocol", connection("anthropic", &service.endpoint, "m"), Some("k"), "cannot_make_illustrations"),
    ] {
        let (result, sent) = call(&connection, key).await;
        assert_eq!(result.err().unwrap_or_else(|| panic!("{name}")).code, code, "{name}");
        assert!(!sent, "{name}");
    }
    assert!(service.seen().is_empty(), "no request reached the service");
    // A connection that says it needs no key is called without one, and no key header is sent.
    let mut open = connection("openai", &service.endpoint, "m");
    open["requires_key"] = json!(false);
    let (result, _) = call(&open, None).await;
    assert!(result.is_ok());
    assert!(service.seen()[0].header("authorization").is_none());
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_a_reply_that_is_too_large_or_too_slow_is_an_error() {
    // The picture and the key go to the address that was set and to no other.
    let other = Service::always(Reply::json(openai_picture(&png(256, 256, 1)))).await;
    let service = Service::always(Reply::redirect(&format!("{}/elsewhere", other.endpoint))).await;
    let (result, sent) = call(&connection("openai", &service.endpoint, "m"), Some("test-key-secret")).await;
    assert_eq!(result.err().unwrap().code, "configuration");
    assert!(sent);
    assert!(other.seen().is_empty(), "the redirect was followed");
    // A reply of more than the picture may be: refused while it is read.
    let big = Service::always(Reply::raw(&vec![b' '; MAX_IMAGE_REPLY_BYTES + 1024])).await;
    let (result, _) = call(&connection("openai", &big.endpoint, "m"), Some("k")).await;
    assert_eq!(result.err().unwrap().code, "answer_too_large");
    // A service that does not answer in time: the call ends with a time-out, and the person is told it may have been billed.
    let slow = Service::always(Reply::json(openai_picture(&png(256, 256, 1))).after(Duration::from_secs(5))).await;
    let _key = tool_seam::place_key("api_img", "k");
    let sent = AtomicBool::new(false);
    let short = PictureLimits { timeout: Duration::from_millis(300), max_answer_bytes: 1024 };
    let started = Instant::now();
    let result = provider(&connection("openai", &slow.endpoint, "m")).image_call(PROMPT, &short, &sent).await;
    let error = result.err().unwrap();
    assert_eq!(error.code, "timeout");
    assert!(error.message.contains("may have been billed"), "{}", error.message);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn a_cancel_before_the_call_sends_nothing_and_a_provider_that_makes_no_pictures_is_refused() {
    let service = Service::always(Reply::json(openai_picture(&png(256, 256, 1)))).await;
    let _key = tool_seam::place_key("api_img", "k");
    let sent = AtomicBool::new(false);
    let cancelled: Cancelled = Arc::new(|| true);
    let stopped = provider(&connection("openai", &service.endpoint, "m")).with_cancelled(Some(cancelled));
    assert_eq!(stopped.image_call(PROMPT, &limits(), &sent).await.err().unwrap().code, "cancelled");
    assert!(service.seen().is_empty() && !sent.load(Ordering::SeqCst));
    // Another kind of provider has no picture call here.
    let deepseek = make_provider(&json!({"provider": "deepseek"}), None).unwrap();
    assert_eq!(deepseek.image_call(PROMPT, &limits(), &sent).await.err().unwrap().code, "cannot_make_illustrations");
    assert_eq!(deepseek.illustration_capability(), PictureCapability::No("provider_not_available"));
    assert_eq!(provider(&connection("gemini", "https://x.example.com", "m")).illustration_capability(), PictureCapability::Yes);
    assert_eq!(provider(&connection("openai", "https://x.example.com", "m")).illustration_capability(), PictureCapability::Yes);
    assert_eq!(provider(&connection("anthropic", "https://x.example.com", "m")).illustration_capability(), PictureCapability::No("provider_not_available"));
}

#[test]
fn base64_is_decoded_as_the_services_write_it() {
    assert_eq!(base64_decode("aGVsbG8="), Some(b"hello".to_vec()));
    assert_eq!(base64_decode("aGVsbG8"), Some(b"hello".to_vec()), "no padding");
    assert_eq!(base64_decode("aGVs\nbG8=\r\n"), Some(b"hello".to_vec()), "line breaks");
    assert_eq!(base64_decode(""), Some(Vec::new()));
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(base64_decode(&crate::renderer::base64(&bytes)), Some(bytes));
    for bad in ["a", "aGVsbG8=x", "aGV$bG8=", "====", "aGVsbG8==="] {
        assert_eq!(base64_decode(bad), None, "{bad}");
    }
}
