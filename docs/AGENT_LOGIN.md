# Non-interactive / agent-driven login

Every alpha provider can be logged in without a human at a terminal prompt.
Add `--json` to get exactly one JSON object on stdout
(`{"status":"authenticated"|"pending"|"cancelled", "provider", "credentials_path", ...}`).
Add `--no-validate` to skip the live provider check (offline/CI).

## API-key providers

`anthropic-api`, `openai-api`, `openrouter`, `gemini`, `cursor`, `bedrock`,
`azure`, and every OpenAI-compatible profile (`deepseek`, `groq`, `openai-compatible`, ...):

```sh
alpha login --provider openrouter --api-key-env OPENROUTER_API_KEY --json   # key from env, not argv
echo "$KEY" | alpha login --provider anthropic-api --api-key - --json        # key from stdin
alpha login --provider bedrock --api-key-env AWS_BEDROCK_KEY --region us-west-2
alpha login --provider azure --api-base https://res.openai.azure.com --model gpt-4.1 --api-key-env AZ_KEY
alpha login --provider azure --api-base https://res.openai.azure.com --model gpt-4.1   # Entra ID
alpha login --provider openai-compatible --api-base http://localhost:11434/v1 --api-key - --model llama3
```

`--provider gemini` with a key saves a Gemini Developer API key. OAuth-only
providers reject `--api-key` with a pointer to the flow below.

## Zero-command setup

Exporting the provider env var (for example `ANTHROPIC_API_KEY`) or writing
`~/.config/alpha/<provider>.env` is also enough. See
[AUTH_CREDENTIAL_SOURCES.md](AUTH_CREDENTIAL_SOURCES.md).

## OAuth / device providers (agent hands a URL to the human)

`claude`, `openai`, `gemini`, `antigravity`, `google`, `copilot`, `muse-subscription`:

```sh
alpha login --provider claude --print-auth-url --json --flow-id a1     # -> {"status":"pending","auth_url":...}
alpha login --provider claude --callback-url "$URL" --flow-id a1 --json  # or --auth-code CODE, or `-` for stdin
alpha login --provider copilot --complete --flow-id a1 --json            # device-code flows
alpha login --provider openai --device-code --json                       # OpenAI device code
alpha login --provider claude --cancel --flow-id a1
```

When stdin is not a terminal, OAuth providers switch to this flow automatically.
A running alpha server is notified of new credentials after every login.
