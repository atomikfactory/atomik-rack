# Atomik Rack

The words this project uses for its own concepts, one name for each. Code, docs and the interface follow these names.

## Assistant

**Request**:
One thing the user asks the assistant: a message in its pane or an inline prompt.
_Avoid_: turn, query

**Request budget**:
The limits one **Request** runs under: its time, tool calls, analyses and proposals.
_Avoid_: limits (alone), quota

**Local provider**:
A model server on this computer, such as Ollama, LM Studio or a llama.cpp server; its **Requests** have no time limit.
_Avoid_: offline model, local model

**Explaining request**:
A request to the assistant that may only read the song and explain; it proposes, generates and measures nothing.
_Avoid_: explain-only request, explain mode

**Activity line**:
The short line a tool call leaves in the assistant's conversation, such as "Read the song".
_Avoid_: activity label, quiet line
