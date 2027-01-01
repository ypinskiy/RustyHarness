//! Phase 2 QA: drive a full streamed completion with a tool call
//! against a mock server replaying the live-captured Ollama
//! tool-call fixture, and verify the request the provider sent.

use futures_util::StreamExt;
use provider::{
    ChatChunk, ChatMessage, ChatProvider, ChatRequest, FinishReason, OpenAiCompatibleProvider,
    ProviderConfig, ToolCallAccumulator, ToolDefinition,
};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

#[tokio::test]
async fn qa_streamed_completion_with_tool_call() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(include_str!("fixtures/03-tool-calls.sse")),
        )
        .mount(&server)
        .await;

    let mut config = ProviderConfig::new("qa", "QA Ollama", format!("{}/v1", server.uri()));
    config.thinking_style = provider::ThinkingStyle::Ollama;
    let provider = OpenAiCompatibleProvider::new(config).expect("client builds");

    let mut request = ChatRequest::new(
        "qwen2.5:0.5b",
        vec![ChatMessage::user("What is the weather in Paris?")],
    );
    request.tools.push(ToolDefinition {
        name: "get_weather".into(),
        description: "Get current weather for a city.".into(),
        parameters: json!({
            "type": "object",
            "properties": { "city": { "type": "string" } },
            "required": ["city"],
        }),
    });

    let mut stream = provider.chat_stream(request).await.expect("stream starts");
    let mut accumulator = ToolCallAccumulator::new();
    let mut finish = None;
    while let Some(chunk) = stream.next().await {
        match chunk {
            ChatChunk::ToolCallDelta(delta) => accumulator.push(delta),
            ChatChunk::Finish { reason, .. } => finish = Some(reason),
            ChatChunk::Error(err) => panic!("unexpected stream error: {err}"),
            ChatChunk::Text(_) | ChatChunk::Reasoning(_) => {}
        }
    }

    let calls = accumulator.finish().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "get_weather");
    assert_eq!(calls[0].arguments, r#"{"city":"Paris"}"#);
    assert_eq!(finish, Some(FinishReason::ToolCalls));

    // The request actually sent matches the QA intent.
    let requests = server.received_requests().await.expect("received requests");
    assert_eq!(requests.len(), 1);
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).expect("request JSON");
    assert_eq!(body["model"], json!("qwen2.5:0.5b"));
    assert_eq!(body["stream"], json!(true));
    assert_eq!(body["tools"][0]["function"]["name"], json!("get_weather"));
}
