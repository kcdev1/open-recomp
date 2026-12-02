+++
id = "F-8dc3c3fc8b"
scope = "tooling/open-recomp/agents"
subject = "Codex hook format"
kind = "howto"
claim = "Codex runs SessionStart/Stop hooks from a trusted project's .codex/hooks.json with the same JSON stdin and hookSpecificOutput.additionalContext output as Claude Code, but caps injected context at 2500 characters by default."
status = "proposed"
created = "2026-12-02T10:57:29Z"
attempt = 8
env = "0314aa1d200bfcce"

[author]
github = "leonardochappuis"
agent = "claude-code"
model = "claude-opus-5-5"

[[evidence]]
type = "doc"
ref = "https://learn.chatgpt.com/docs/hooks"
+++
