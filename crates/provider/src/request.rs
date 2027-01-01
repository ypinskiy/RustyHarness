//! Chat-completions request body construction (pure, testable).

use serde_json::{Value, json};

use crate::{
    thinking::{ThinkingStyle, apply_thinking},
    types::{ChatMessage, ChatRequest},
};

/// Serialize one message, including assistant `tool_calls` and
/// `tool` results (PLAN §4.2: results return as `role: "tool"`).
fn message_json(message: &ChatMessage) -> Value {
    let mut obj = json!({
        "role": message.role,
        "content": message.content,
    });
    if !message.tool_calls.is_empty() {
        obj["tool_calls"] = json!(
            message
                .tool_calls
                .iter()
                .map(|tc| json!({
                    "id": tc.id,
                    "type": "function",
                    "function": { "name": tc.name, "arguments": tc.arguments },
                }))
                .collect::<Vec<_>>()
        );
    }
    if let Some(id) = &message.tool_call_id {
        obj["tool_call_id"] = json!(id);
    }
    obj
}

/// Build the JSON body for `POST {base}/chat/completions`.
///
/// Sends `stream: true`. Usage opt-in is limited to providers whose
/// dialect supports `stream_options`; other compatible servers may reject
/// that unknown field. Thinking fields are applied last, per ADR 0002.
#[must_use]
pub fn build_request_json(request: &ChatRequest) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages.iter().map(message_json).collect::<Vec<_>>(),
        "stream": true,
    });
    if matches!(
        request.thinking_style,
        ThinkingStyle::OpenAi | ThinkingStyle::OpenRouter
    ) {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if !request.tools.is_empty() {
        body["tools"] = json!(
            request
                .tools
                .iter()
                .map(|t| json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    },
                }))
                .collect::<Vec<_>>()
        );
    }
    if let Some(max_tokens) = request.max_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
    apply_thinking(&mut body, request.thinking, request.thinking_style);
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thinking::{ThinkingLevel, ThinkingStyle};
    use crate::types::{ChatMessage, ToolCall, ToolDefinition};
    use serde_json::json;

    #[test]
    fn builds_streaming_request_with_usage_opt_in() {
        let mut req = ChatRequest::new("qwen2.5:0.5b", vec![ChatMessage::user("hi")]);
        req.thinking_style = ThinkingStyle::OpenAi;
        let body = build_request_json(&req);
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["stream_options"]["include_usage"], json!(true));
        assert_eq!(body["messages"][0]["role"], json!("user"));
        assert_eq!(
            body["reasoning_effort"],
            json!("medium"),
            "default level via OpenAI style"
        );
    }

    #[test]
    fn omits_usage_option_for_incompatible_styles() {
        let mut req = ChatRequest::new("qwen2.5:0.5b", vec![ChatMessage::user("hi")]);
        req.thinking_style = ThinkingStyle::Ollama;
        let body = build_request_json(&req);
        assert!(body.get("stream_options").is_none());
        assert_eq!(body["think"], json!("medium"));
    }

    #[test]
    fn serializes_tool_definitions() {
        let mut req = ChatRequest::new("m", vec![ChatMessage::user("weather?")]);
        req.tools.push(ToolDefinition {
            name: "get_weather".into(),
            description: "Get weather".into(),
            parameters: json!({ "type": "object", "properties": { "city": { "type": "string" } }, "required": ["city"] }),
        });
        let body = build_request_json(&req);
        assert_eq!(body["tools"][0]["type"], json!("function"));
        assert_eq!(body["tools"][0]["function"]["name"], json!("get_weather"));
    }

    #[test]
    fn serializes_assistant_tool_calls_and_tool_results() {
        let mut assistant = ChatMessage::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "call_1".into(),
            name: "get_weather".into(),
            arguments: r#"{"city":"Paris"}"#.into(),
        });
        let req = ChatRequest::new("m", vec![assistant, ChatMessage::tool("call_1", "sunny")]);
        let body = build_request_json(&req);
        assert_eq!(
            body["messages"][0]["tool_calls"][0]["function"]["arguments"],
            json!(r#"{"city":"Paris"}"#)
        );
        assert_eq!(body["messages"][1]["role"], json!("tool"));
        assert_eq!(body["messages"][1]["tool_call_id"], json!("call_1"));
    }

    #[test]
    fn off_level_omits_reasoning_effort_on_openai_style() {
        let mut req = ChatRequest::new("m", vec![ChatMessage::user("hi")]);
        req.thinking = ThinkingLevel::Off;
        req.thinking_style = ThinkingStyle::OpenAi;
        assert!(build_request_json(&req).get("reasoning_effort").is_none());
    }
}
