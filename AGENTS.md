<!-- SPECKIT START -->
For additional context about technologies to be used, project structure,
shell commands, and other important information, read the current plan:
specs/001-rollback-netcode-engine/plan.md
<!-- SPECKIT END -->

## Question protocol

When the engine state is uncertain (visual output, runtime behavior that can't
be captured in logs), use the `question` tool to ask targeted questions via the
UI menu. Never guess — always ask.

### When to use questions

- Visual output: what renders on screen? What color? What orientation?
- Runtime behavior: does the window open? Does it freeze? Does it crash?
- User preference: keep or remove? Enable or disable? Which option?

### Question format

- **`header`**: 2-4 words, describes the topic (max 30 chars)
- **`question`**: Complete sentence describing the choice
- **`options`**: 2-4 choices, each with:
  - `label`: 1-5 words, actionable description
  - `description`: 1-line explanation of what this choice means

### Example

```
header: "Visual output"
question: "What do you see on screen?"
options:
  - "Cube visible, character missing" → explanation
  - "Character visible, but white"
  - "Both visible with texture"
  - "Nothing renders"
```

### Rules

1. Never ask a question you can answer from code, logs, or tests
2. Always provide a clear default/recommendation as the first option
3. Max 4 options per question
4. Group related questions together in one ask call
5. After receiving answers, act immediately — don't re-ask
