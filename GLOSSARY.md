# Atomik Rack

The words this project uses for its own concepts, one name for each. Code, docs and the interface follow these names.

## Assistant

**Request**:
One thing the user asks the assistant: a message in its pane or an inline prompt.
_Avoid_: turn, query

**Turn**:
One round trip to the model: the history goes out, and the model answers with text, tool calls, or both. A **Request** is one or more turns.

**Request budget**:
The limits one **Request** runs under: its time, tool calls, analyses and proposals.
_Avoid_: limits (alone), quota

**Local provider**:
A model server on this computer, such as Ollama, LM Studio or a llama.cpp server; its **Requests** have no time limit.
_Avoid_: offline model, local model

**Proposal**:
A titled list of **Items** the assistant drafts; nothing in the song changes until the user accepts it.
_Avoid_: suggestion, plan

**Item**:
One checkable part of a **Proposal**, made of **Ops**; the user can accept it with the items it depends on.
_Avoid_: step, change

**Op**:
One edit of the song in the assistant's vocabulary, such as `add_clip` or `set_tempo`.
_Avoid_: operation, action, command (a command is the app's own, as in `run_command`)

**Explaining request**:
A request to the assistant that may only read the song and explain; it proposes, generates and measures nothing.
_Avoid_: explain-only request, explain mode

**Activity line**:
The short line a tool call leaves in the assistant's conversation, such as "Read the song".
_Avoid_: activity label, quiet line

**Base song**:
The song as it was before a preview: what the assistant reads and proposes against while a preview is showing.
_Avoid_: original song, pre-preview document

## Commands

**Command**:
Something the user can run by its **Command id** from a key, a menu, the palette or a gesture, such as `edit.duplicate`.
_Avoid_: action (an assistant **Op** is not a command), shortcut

**Command id**:
A **Command**'s dotted name, the one name keys, menus, the palette and gestures all use.
_Avoid_: command name, action id

## Plugins

**ARA opener**:
What a plugin backend offers to open the ARA document of one of its plugins. It gives the document at once for a plugin in this process, or an opening to poll for a plugin in a child process of its own; callers never ask where plugins run.

**Ask and collect**:
How the app deals with a plugin that may be slow: it asks (for a state capture or a preset load) and collects the answer on a later frame, and the manager tracks the request once per instance. Live, nothing waits; offline, the ask waits, so a bounce sees the same thing every run.

**Plugin slot**:
Everything the app knows about one plugin device's instance: whether it is queued, starting, live, crashed or a **Stand-in**, plus its reload history. Only the slot changes that state.

**Stand-in**:
A plugin device with no running instance. It keeps its saved state and passes audio through or stays silent until the plugin loads.
