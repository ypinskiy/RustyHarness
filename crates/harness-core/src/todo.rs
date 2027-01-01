//! Session-branch-backed `todo` tool.
//!
//! This ports `C:\Users\gene\.pi\agent\extensions\todo.ts`: callers read or
//! replace the complete list, each item has a stable ID, status, and priority,
//! and the latest snapshot is reconstructed from persisted tool-result details.

use std::collections::HashSet;

use provider::ToolDefinition;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    model::{Block, Message},
    tool::ToolOutput,
};

pub const TODO_TOOL: &str = "todo";
pub const MAX_TODOS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
    Cancelled,
}

impl TodoStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TodoPriority {
    Low,
    #[default]
    Medium,
    High,
}

impl TodoPriority {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    /// Stable unique identifier, reused across updates.
    pub id: String,
    /// Brief description of the task.
    pub content: String,
    #[serde(default)]
    pub status: TodoStatus,
    #[serde(default)]
    pub priority: TodoPriority,
}

/// Provider-facing schema and instructions for the internal tool.
#[must_use]
pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: TODO_TOOL.to_string(),
        description: "Manage a persistent todo list. Use action='read' to retrieve the current list, or action='write' with the complete todos array to replace it. Each todo has a stable unique id, content, status (pending, in_progress, completed, cancelled), and priority (low, medium, high). Status defaults to pending and priority to medium. A list can contain at most 100 todos, and IDs must be unique. Use todo when the user asks to plan, update, or track a task list; when writing, provide the full array including unchanged items and reuse stable IDs.".to_string(),
        parameters: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["read", "write"],
                    "description": "Use 'read' to view the current list, or 'write' to replace it"
                },
                "todos": {
                    "type": "array",
                    "maxItems": MAX_TODOS,
                    "description": "Required when action='write': the full todo list, which replaces the previous one",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "id": { "type": "string", "description": "Stable unique identifier for the task, reused across updates" },
                            "content": { "type": "string", "description": "Brief description of the task" },
                            "status": {
                                "type": "string",
                                "enum": ["pending", "in_progress", "completed", "cancelled"],
                                "default": "pending",
                                "description": "Current status of the task"
                            },
                            "priority": {
                                "type": "string",
                                "enum": ["low", "medium", "high"],
                                "default": "medium",
                                "description": "Priority level of the task"
                            }
                        },
                        "required": ["id", "content"]
                    }
                }
            },
            "required": ["action"]
        }),
    }
}

fn unique_ids(items: &[TodoItem]) -> bool {
    let mut ids = HashSet::new();
    items.iter().all(|item| ids.insert(item.id.as_str()))
}

fn decode_todos(value: &Value) -> Option<Vec<TodoItem>> {
    let items: Vec<TodoItem> = serde_json::from_value(value.clone()).ok()?;
    if items.len() > MAX_TODOS || !unique_ids(&items) {
        return None;
    }
    Some(items)
}

/// Validate arguments before changing state, matching Pi's `write_todos()`.
///
/// # Errors
///
/// Returns a message when the schema, required fields, item limit, or ID
/// uniqueness rules are violated.
pub fn validate_todo_args(args: &Value) -> Result<(), String> {
    let validator = jsonschema::validator_for(&definition().parameters)
        .map_err(|error| format!("invalid todo schema: {error}"))?;
    if let Some(error) = validator.iter_errors(args).next() {
        return Err(format!("{}: {error}", error.instance_path));
    }
    if args.get("action").and_then(Value::as_str) == Some("write") {
        let Some(value) = args.get("todos") else {
            return Err("todos is required when action='write'".to_string());
        };
        let Some(items) = value.as_array() else {
            return Err("todos must be an array when action='write'".to_string());
        };
        if items.len() > MAX_TODOS {
            return Err(format!("Cannot store more than {MAX_TODOS} todos"));
        }
        let mut ids = HashSet::new();
        for item in items {
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "todo id must be a string".to_string())?;
            if !ids.insert(id) {
                return Err("Todo IDs must be unique".to_string());
            }
        }
    }
    Ok(())
}

fn format_todo(todo: &TodoItem) -> String {
    format!(
        "- {}: {} [status: {}; priority: {}]",
        todo.id,
        todo.content,
        todo.status.as_str(),
        todo.priority.as_str()
    )
}

fn make_result(action: &str, todos: &[TodoItem]) -> ToolOutput {
    let verb = if action == "read" {
        "Retrieved"
    } else {
        "Updated"
    };
    let message = format!("{verb} {} todos", todos.len());
    let list = if todos.is_empty() {
        "No todos".to_string()
    } else {
        todos.iter().map(format_todo).collect::<Vec<_>>().join("\n")
    };
    let content = format!("{message}\n{list}");
    let details = json!({
        "action": action,
        "verb": verb,
        "todos": todos,
        "total_count": todos.len(),
        "message": message,
    });
    ToolOutput {
        content,
        is_error: false,
        details: Some(details),
    }
}

/// Execute one todo call against the current branch snapshot. Errors leave
/// the caller's state untouched; successful results carry a new snapshot in
/// `details` for persistence and later branch reconstruction.
#[must_use]
pub fn execute_todo(args: &Value, current: &[TodoItem]) -> ToolOutput {
    if let Err(error) = validate_todo_args(args) {
        return ToolOutput::error(format!("Invalid arguments for todo: {error}"));
    }
    match args.get("action").and_then(Value::as_str) {
        Some("read") => make_result("read", current),
        Some("write") => {
            let Some(value) = args.get("todos") else {
                return ToolOutput::error("todos is required when action='write'");
            };
            match decode_todos(value) {
                Some(todos) => make_result("write", &todos),
                None => ToolOutput::error("Invalid todo list"),
            }
        }
        _ => ToolOutput::error("Unknown todo action"),
    }
}

/// Extract a valid snapshot from a todo tool result's details.
pub(crate) fn todos_from_details(details: Option<&Value>) -> Option<Vec<TodoItem>> {
    decode_todos(details?.get("todos")?)
}

/// Reconstruct the latest todo snapshot from messages on a session branch.
/// Later snapshots replace earlier ones, just as in Pi's session-tree loader.
#[must_use]
pub fn state_from_messages(messages: &[Message]) -> Vec<TodoItem> {
    let mut state = Vec::new();
    for block in messages.iter().flat_map(|message| &message.blocks) {
        if let Block::ToolResult {
            tool,
            is_error,
            details: Some(details),
            ..
        } = block
            && tool == TODO_TOOL
            && !is_error
            && let Some(todos) = todos_from_details(Some(details))
        {
            state = todos;
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Message, MessageRole};

    fn item(id: &str, content: &str) -> TodoItem {
        TodoItem {
            id: id.to_string(),
            content: content.to_string(),
            status: TodoStatus::Pending,
            priority: TodoPriority::Medium,
        }
    }

    fn result_message(tool: &str, details: Value) -> Message {
        Message::new(
            MessageRole::Tool,
            vec![Block::ToolResult {
                tool_call_id: "call-1".to_string(),
                tool: tool.to_string(),
                content: "result".to_string(),
                is_error: false,
                redacted: false,
                details: Some(details),
            }],
        )
    }

    #[test]
    fn read_write_defaults_and_formatting_match_pi() {
        let output = execute_todo(&json!({"action": "read"}), &[]);
        assert!(!output.is_error);
        assert_eq!(output.content, "Retrieved 0 todos\nNo todos");

        let output = execute_todo(
            &json!({
                "action": "write",
                "todos": [{"id": "task-1", "content": "Write tests"}]
            }),
            &[],
        );
        assert!(!output.is_error);
        assert_eq!(
            output.content,
            "Updated 1 todos\n- task-1: Write tests [status: pending; priority: medium]"
        );
        let details = output.details.unwrap();
        assert_eq!(details["total_count"], 1);
        assert_eq!(details["verb"], "Updated");
        assert_eq!(details["todos"][0]["status"], "pending");
        assert_eq!(details["todos"][0]["priority"], "medium");
    }

    #[test]
    fn write_validates_before_replacing_state() {
        let current = vec![item("task-1", "keep me")];
        for args in [
            json!({"action": "write"}),
            json!({"action": "write", "todos": [
                {"id": "duplicate", "content": "one"},
                {"id": "duplicate", "content": "two"}
            ]}),
            json!({"action": "write", "todos": vec![json!({"id": "x", "content": "x"}); 101]}),
        ] {
            let output = execute_todo(&args, &current);
            assert!(output.is_error);
            assert!(output.details.is_none());
        }
        let output = execute_todo(&json!({"action": "read"}), &current);
        assert!(output.content.contains("keep me"));
    }

    #[test]
    fn state_is_reconstructed_from_latest_details_on_branch() {
        let first = execute_todo(
            &json!({"action": "write", "todos": [{"id": "one", "content": "first"}]}),
            &[],
        );
        let second = execute_todo(
            &json!({"action": "write", "todos": [
                {"id": "one", "content": "first", "status": "completed"},
                {"id": "two", "content": "second", "priority": "high"}
            ]}),
            &[],
        );
        let messages = vec![
            result_message("other", json!({"todos": [item("bad", "bad")]})),
            result_message(TODO_TOOL, first.details.unwrap()),
            result_message(TODO_TOOL, second.details.unwrap()),
        ];
        let state = state_from_messages(&messages);
        assert_eq!(state.len(), 2);
        assert_eq!(state[0].status, TodoStatus::Completed);
        assert_eq!(state[1].priority, TodoPriority::High);
    }

    #[test]
    fn details_survive_session_json_round_trip() {
        let output = execute_todo(
            &json!({"action": "write", "todos": [
                {"id": "persisted", "content": "survive reload", "status": "in_progress"}
            ]}),
            &[],
        );
        let messages = vec![result_message(TODO_TOOL, output.details.unwrap())];
        let encoded = serde_json::to_string(&messages).unwrap();
        let decoded: Vec<Message> = serde_json::from_str(&encoded).unwrap();
        let state = state_from_messages(&decoded);
        assert_eq!(state.len(), 1);
        assert_eq!(state[0].id, "persisted");
        assert_eq!(state[0].status, TodoStatus::InProgress);
    }

    #[test]
    fn invalid_details_do_not_replace_valid_state() {
        let valid = execute_todo(
            &json!({"action": "write", "todos": [{"id": "one", "content": "valid"}]}),
            &[],
        );
        let messages = vec![
            result_message(TODO_TOOL, valid.details.unwrap()),
            result_message(TODO_TOOL, json!({"todos": [{"id": "bad"}]})),
        ];
        assert_eq!(state_from_messages(&messages), vec![item("one", "valid")]);
    }
}
