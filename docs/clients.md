# Connecting AI apps

Checked in December 2026. These apps change often, so menu names may differ.

| App | Works | How |
|---|---|---|
| ChatGPT on the web | Yes | [Custom MCP server](#chatgpt-on-the-web), you sign in with a code |
| Claude on the web and phone | Yes | [Custom connector](#claude-on-the-web-and-phone), you sign in with a code |
| Claude Desktop | Yes | Custom connector, or [on your computer](#claude-desktop) |
| Claude Code | Yes | [One command](#claude-code) |
| ChatGPT desktop app, Codex CLI and IDE extension | Yes | [MCP servers](#chatgpt-desktop-app-and-codex) |
| Gemini CLI | Yes | [One command](#gemini-cli) |
| Gemini on the web and phone | Maybe | [Custom app](#gemini-on-the-web-and-phone), sign-in problems are reported |

## Before you start

Choose where the MCP server runs:

- **On your computer:** [install it](../README.md#use-it-on-your-computer) and run `typserif-mcp login typst.example.com` once. It shows a page where you choose what agents may do, and asks for the code from that page. The app starts the server, and nothing is open to the network.
- **As a web server:** follow [Run it as a web server](../README.md#run-it-as-a-web-server). Web apps connect from their own servers, so it needs a public HTTPS address. `localhost` and addresses inside your network do not work for them.

The steps below use `https://mcp.example.com/mcp`. Replace it with your own address. Where you see `td_your_api_key_here`, create a key for that app under **Settings → API Keys**, so you can turn one off without the others.

## ChatGPT on the web

Needs a web server with sign-in. Your plan or workspace has to allow custom MCP servers.

1. Open **Plugins** in ChatGPT, choose the plus button, then **Add custom MCP server**.
2. Enter a name and the server URL `https://mcp.example.com/mcp`.
3. Choose **OAuth** for authentication and leave the client ID and secret empty.
4. Confirm the warning and choose **Create as a plugin**.
5. Install the plugin from your personal plugins and connect it. A page of your MCP server opens.
6. Follow **Open Typserif**, choose what ChatGPT may do, and enter the code on the page.
7. In a chat, type `@` and choose the plugin.

ChatGPT asks before it changes anything. After you change what the key may do, refresh the plugin in its settings so ChatGPT loads the right tools.

## Claude on the web and phone

Needs a shared server. On the Free plan you can add one custom connector.

1. Open [claude.ai/customize/connectors](https://claude.ai/customize/connectors).
2. Choose **Add**, then **Add custom connector**.
3. Enter `https://mcp.example.com/mcp` and choose **Continue**.
4. Under **Sign-in method**, choose **OAuth** and keep **Automatic registration (DCR)**. Then choose **Add**.
5. Choose **Connect**. A page of your MCP server opens. Follow **Open Typserif**, choose what Claude may do, and enter the code on the page.
6. Turn the connector on in a conversation.

If your server has no sign-in, choose **API key** in step 4, paste a Typserif key and send it as **Authorization: Bearer**.

The connector also works in the Claude apps where you use the same account.

On Team and Enterprise plans, an owner adds the connector under **Organization settings > Connectors**. With **OAuth**, each member then signs in with their own Typserif account. With **API key**, everyone in the organization uses the same key, so prefer OAuth.

## Claude Desktop

Use the connector above, or run the server on your computer:

1. Open **Settings > Developer > Edit Config**. The file is called `claude_desktop_config.json`.
2. Add the server:

   ```json
   {
     "mcpServers": {
       "typserif": { "command": "typserif-mcp" }
     }
   }
   ```

3. Quit Claude Desktop completely and open it again.

If it does not start, use the full path of the program, such as `/home/alice/.cargo/bin/typserif-mcp`.

## Claude Code

Shared server:

```bash
claude mcp add --transport http typserif https://mcp.example.com/mcp \
  --header "Authorization: Bearer td_your_api_key_here"
```

On your computer:

```bash
claude mcp add typserif -- typserif-mcp
```

Check it with `claude mcp list`, or `/mcp` inside Claude Code.

## ChatGPT desktop app and Codex

The ChatGPT desktop app, the Codex CLI and the IDE extension share `~/.codex/config.toml`, so you only set this up once.

On your computer:

```toml
[mcp_servers.typserif]
command = "typserif-mcp"
```

Shared server, with the key in the environment variable `TYPSERIF_API_KEY`:

```toml
[mcp_servers.typserif]
url = "https://mcp.example.com/mcp"
bearer_token_env_var = "TYPSERIF_API_KEY"
```

You can also add the server under **Settings > MCP servers > Add server** in the desktop app. Restart the app, then type `/mcp` to see whether it is connected.

## Gemini CLI

Shared server:

```bash
gemini mcp add --scope user --transport http \
  --header "Authorization: Bearer td_your_api_key_here" \
  typserif https://mcp.example.com/mcp
```

On your computer:

```bash
gemini mcp add --scope user typserif typserif-mcp
```

Check it with `gemini mcp list`. Keep `--scope user`: without it, your key is saved in the folder you are in, where it could end up in a repository.

## Gemini on the web and phone

Needs a web server with sign-in. Google limits custom apps to some personal accounts and countries.

1. Open [gemini.google.com](https://gemini.google.com) and find **Connected Apps** in the settings.
2. Choose **Add a custom app** and enter `https://mcp.example.com/mcp`.
3. Sign in on the page that opens, with a code from Typserif.

Developers report that Gemini sometimes does not finish signing in, even when the server works. If that happens, use Gemini CLI.

## What not to do

Do not choose **No authentication** together with a proxy that adds your key to every request. Anyone who finds the address could then use your documents with your key.

## Try it

Ask: "Use Typserif to show which account you are connected to." The app should call `whoami` and name your account and the permissions of the key.

| Problem | Likely cause |
|---|---|
| `401` | The key is missing, wrong, expired or deleted. On your computer, run `typserif-mcp login` again. |
| "This server does not allow signing in to this app" | Add the app's host to `MCP_SIGN_IN_HOSTS`. |
| Every app was disconnected | `MCP_SECRET` changed. Connect the apps again. |
| `403` before any tool runs | The address is not in `MCP_ALLOWED_HOSTS`, or a web page called the server. |
| Tools are missing | The key lacks the scope, or an administrator turned it off. Reconnect after changing it. |
| The app cannot reach the server | The address is not public, or has no valid HTTPS certificate. |

Let the app ask before it changes anything, at least until you know how it works with your documents.

## Sources

- [Claude: add a connector that isn't in the directory](https://claude.com/docs/connectors/custom/add-unlisted)
- [Claude Code: MCP](https://code.claude.com/docs/en/mcp)
- [OpenAI: MCP in Codex and the ChatGPT desktop app](https://developers.openai.com/codex/mcp)
- [OpenAI: add a custom MCP server in ChatGPT](https://developers.openai.com/api/docs/guides/developer-mode)
- [Gemini CLI: MCP servers](https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md)
- [Gemini Apps: custom apps](https://support.google.com/gemini/answer/17209137)
