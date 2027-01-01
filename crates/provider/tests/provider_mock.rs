//! Provider tests against a wiremock server replaying the live
//! Phase 0 fixtures in `tests/fixtures/`.

use futures_util::StreamExt;
use provider::{
    ChatChunk, ChatMessage, ChatProvider, ChatRequest, FinishReason, OpenAiCompatibleProvider,
    ProviderConfig, ProviderError, ToolCallAccumulator,
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

fn provider_for(server: &MockServer, api_key: Option<&str>) -> OpenAiCompatibleProvider {
    let mut config = ProviderConfig::new("test", "Test", format!("{}/v1", server.uri()));
    config.api_key = api_key.map(str::to_string);
    OpenAiCompatibleProvider::new(config).expect("client builds")
}

async fn collect(provider: &OpenAiCompatibleProvider, request: ChatRequest) -> Vec<ChatChunk> {
    let mut stream = provider.chat_stream(request).await.expect("stream starts");
    let mut chunks = Vec::new();
    while let Some(chunk) = stream.next().await {
        chunks.push(chunk);
    }
    chunks
}

fn sse_template(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

#[tokio::test]
async fn list_models_ollama_fixture_is_all_unknown() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(include_str!("fixtures/models-ollama.json")),
        )
        .mount(&server)
        .await;

    let models = provider_for(&server, None)
        .list_models()
        .await
        .expect("list_models");
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "deepseek-r1:1.5b");
    assert_eq!(
        models[0].context_window, None,
        "Ollama /models reports no window"
    );
    assert_eq!(models[0].capabilities.supports_tools, None);
    assert_eq!(models[0].capabilities.supports_reasoning, None);
}

#[tokio::test]
async fn list_models_parses_capability_metadata() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(include_str!("fixtures/models-with-capabilities.json")),
        )
        .mount(&server)
        .await;

    let models = provider_for(&server, None)
        .list_models()
        .await
        .expect("list_models");
    assert_eq!(models[0].context_window, Some(128_000));
    assert_eq!(models[0].capabilities.max_output_tokens, Some(4096));
    assert_eq!(models[0].capabilities.supports_tools, Some(true));
    assert_eq!(models[0].capabilities.supports_reasoning, Some(true));
    assert_eq!(models[0].capabilities.supports_vision, Some(false));

    // Second entry uses `context_length` + a capabilities list.
    assert_eq!(models[1].context_window, Some(32_768));
    assert_eq!(models[1].capabilities.supports_tools, Some(true));
    assert_eq!(models[1].capabilities.supports_vision, Some(true));
    assert_eq!(models[1].capabilities.supports_reasoning, None);
}

#[tokio::test]
async fn test_connection_ok_and_401_is_typed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    provider_for(&server, None)
        .test_connection()
        .await
        .expect("200 is ok");

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_string(include_str!("fixtures/04-error-unknown-model.json")),
        )
        .mount(&server)
        .await;
    let err = provider_for(&server, Some("bad-key"))
        .test_connection()
        .await
        .expect_err("401 must error");
    assert!(
        matches!(err, ProviderError::HttpStatus { status: 401, .. }),
        "{err}"
    );
}

#[tokio::test]
async fn chat_plain_text_accumulates_and_finish_carries_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_template(include_str!("fixtures/01-plain-text.sse")))
        .mount(&server)
        .await;

    let provider = provider_for(&server, None);
    let chunks = collect(
        &provider,
        ChatRequest::new("qwen2.5:0.5b", vec![ChatMessage::user("Say hello.")]),
    )
    .await;

    let text: String = chunks
        .iter()
        .filter_map(|c| match c {
            ChatChunk::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Hello! It's a pleasure to meet you.");

    // Usage chunk follows the finish chunk in this fixture; the
    // driver must merge it into the single Finish chunk.
    let finish = chunks.iter().find_map(|c| match c {
        ChatChunk::Finish { reason, usage } => Some((reason, usage)),
        _ => None,
    });
    let (reason, usage) = finish.expect("finish chunk");
    assert_eq!(reason, &FinishReason::Stop);
    let usage = usage.as_ref().expect("usage merged into finish");
    assert_eq!(usage.prompt_tokens, 36);
    assert_eq!(usage.completion_tokens, 11);
    assert_eq!(usage.total(), 47);
}

#[tokio::test]
async fn chat_reasoning_fixture_yields_reasoning_chunks() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_template(include_str!("fixtures/02-reasoning.sse")))
        .mount(&server)
        .await;

    let provider = provider_for(&server, None);
    let chunks = collect(
        &provider,
        ChatRequest::new(
            "deepseek-r1:1.5b",
            vec![ChatMessage::user("What is 17 + 25?")],
        ),
    )
    .await;

    let reasoning: String = chunks
        .iter()
        .filter_map(|c| match c {
            ChatChunk::Reasoning(r) => Some(r.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        !reasoning.is_empty(),
        "deepseek-r1 fixture must yield reasoning"
    );
    assert!(
        chunks.iter().any(|c| matches!(c, ChatChunk::Text(_))),
        "fixture must also yield content"
    );
    assert!(
        chunks.iter().any(|c| matches!(
            c,
            ChatChunk::Finish {
                reason: FinishReason::Stop,
                ..
            }
        )),
        "fixture ends with finish_reason stop"
    );
}

#[tokio::test]
async fn chat_tool_calls_reassembled_by_index() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_template(include_str!("fixtures/03-tool-calls.sse")))
        .mount(&server)
        .await;

    let provider = provider_for(&server, None);
    let chunks = collect(
        &provider,
        ChatRequest::new("qwen2.5:0.5b", vec![ChatMessage::user("Weather in Paris?")]),
    )
    .await;

    let mut acc = ToolCallAccumulator::new();
    for chunk in &chunks {
        if let ChatChunk::ToolCallDelta(delta) = chunk {
            acc.push(delta.clone());
        }
    }
    let calls = acc.finish().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "get_weather");
    assert_eq!(calls[0].arguments, r#"{"city":"Paris"}"#);
    assert!(
        chunks.iter().any(|c| matches!(
            c,
            ChatChunk::Finish {
                reason: FinishReason::ToolCalls,
                ..
            }
        )),
        "fixture ends with finish_reason tool_calls"
    );
}

#[tokio::test]
async fn malformed_chunk_is_error_and_stream_continues() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_template(include_str!("fixtures/malformed-chunk.sse")))
        .mount(&server)
        .await;

    let provider = provider_for(&server, None);
    let chunks = collect(
        &provider,
        ChatRequest::new("qwen2.5:0.5b", vec![ChatMessage::user("hi")]),
    )
    .await;

    assert!(
        chunks
            .iter()
            .any(|c| matches!(c, ChatChunk::Error(ProviderError::MalformedChunk(_)))),
        "bad JSON line must surface as a chunk error: {chunks:?}"
    );
    let text: String = chunks
        .iter()
        .filter_map(|c| match c {
            ChatChunk::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        text, "before after",
        "valid chunks around the bad one still stream"
    );
    assert!(
        chunks.iter().any(|c| matches!(
            c,
            ChatChunk::Finish {
                reason: FinishReason::Stop,
                ..
            }
        )),
        "stream reaches finish despite malformed chunk"
    );
}

#[tokio::test]
async fn chat_non_2xx_returns_typed_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_string(include_str!("fixtures/04-error-unknown-model.json")),
        )
        .mount(&server)
        .await;

    let result = provider_for(&server, None)
        .chat_stream(ChatRequest::new(
            "no-such-model:0.0",
            vec![ChatMessage::user("hi")],
        ))
        .await;
    let Err(err) = result else {
        panic!("404 must error before streaming");
    };
    assert!(
        matches!(err, ProviderError::HttpStatus { status: 404, .. }),
        "{err}"
    );
}

#[tokio::test]
async fn authorization_header_is_injected() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"data":[]}"#))
        .mount(&server)
        .await;

    provider_for(&server, Some("test-key"))
        .list_models()
        .await
        .expect("mock only matches with the Bearer header");
}

#[tokio::test]
async fn probe_capabilities_detects_reasoning_field() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "choices": [{ "message": { "role": "assistant", "content": "", "reasoning_content": "…" } }]
        })))
        .mount(&server)
        .await;

    let caps = provider_for(&server, None)
        .probe_capabilities("some-reasoning-model")
        .await
        .expect("probe ok");
    assert_eq!(caps.supports_reasoning, Some(true));
}
