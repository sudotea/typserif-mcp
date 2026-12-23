# Typserif MCP

[![CI](https://img.shields.io/github/actions/workflow/status/sudotea/typserif-mcp/ci.yml?branch=main&label=CI&logo=githubactions&logoColor=white)](https://github.com/sudotea/typserif-mcp/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/sudotea/typserif-mcp?logo=github&logoColor=white)](https://github.com/sudotea/typserif-mcp/releases/latest)
[![Docker image](https://img.shields.io/badge/Docker-ghcr.io-2496ED?logo=docker&logoColor=white)](https://github.com/sudotea/typserif-mcp/pkgs/container/typserif-mcp)
[![MCP server](https://img.shields.io/badge/MCP-server-6E56CF?logo=modelcontextprotocol&logoColor=white)](https://modelcontextprotocol.io)
[![Rust 1.94 or later](https://img.shields.io/badge/Rust-1.94%2B-B7410E?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License: Apache 2.0](https://img.shields.io/github/license/sudotea/typserif-mcp)](LICENSE)
[![Discord](https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/gRsKdTYj7A)

An [MCP](https://modelcontextprotocol.io) server for [Typserif](https://github.com/sudotea/Typserif). It lets AI agents find, read, review, edit and compile Typst and LaTeX documents and projects, with the permissions of a normal Typserif API key.

It needs Typserif 2.5.4 or later.

## What agents may do

1. An administrator turns on what keys may do under **Site Settings → API Access → Permissions**. Rendering and reading always work.
2. Choose the permissions when you connect an agent, or when you create a key under **Settings → API Keys**.

| To let an agent | Choose |
|---|---|
| Read documents and check them for errors | `read` |
| See pages as images | `render` |
| Comment and suggest changes that people decide on | `read`, `review` |
| Edit text and create documents and projects | `read`, `edit` |
| Pull and push Git repositories | `read`, `git` |

Limit the agent to chosen documents, projects or folders when it does not need everything.

See the [Typserif docs](https://sudotea.github.io/Typserif/guide/mcp/) for steps for Claude, ChatGPT, Codex and Gemini.

## Use it on your computer

On Linux and macOS:

```bash
curl -fsSL https://sudotea.dev/typserif-mcp/install.sh | sh
```

The script downloads the latest release, compares it with its checksum and puts it in `~/.local/bin`. Run it again to update. Set `TYPSERIF_MCP_DIR` for another folder, or `TYPSERIF_MCP_VERSION` for another version. On Windows, download the ZIP file from the [releases](https://github.com/sudotea/typserif-mcp/releases). With Rust 1.94 or later you can also run `cargo install --path .`.

Connect it to your Typserif server:

```bash
typserif-mcp login typst.example.com
```

It shows a page where you choose what agents may do. Enter the code from that page, and you are connected:

```text
  ██████████████████████
  ██▀      ████      ▀██
  █▀    ▄▄ ████ █▄▄   ▀█
       ██▀ ████  ██
      ███▄ ████   ▀
       ████▄▄▀▀            Typserif MCP
        ▀███████▄▄         Version 0.1.2
           ▄▀▀█████        Connect your AI apps to Typserif
      ▄▄   ███▄ ▀███
      ██▄  ████  ██▀
      ▀███ ████ ██▀
           ████
        ▄▄██████▄▄

  1  Open this page and choose what the agent may do
     https://typst.example.com/connect

  2  Enter the code from that page
     Code: Y8AN-FSCD

  ✓  Connected as alice
     Profile       typst.example.com (now in use)
     Permissions   render, read, review
     Access ends   2027-03-20 (UTC)
     Key saved in  /home/alice/.config/typserif-mcp/profiles.json
                   Only your user account can read it.

  Add it to your AI app
     Claude Code   claude mcp add --scope user typserif -- typserif-mcp
     Other apps    Add an MCP server with the command typserif-mcp
     Guide         https://sudotea.github.io/Typserif/guide/mcp/
```

Then add the server to your MCP client. Most clients use this format:

```json
{
  "mcpServers": {
    "typserif": { "command": "typserif-mcp" }
  }
}
```

The key is saved in `~/.config/typserif-mcp/profiles.json` (`%APPDATA%` on Windows), where only your user account can read it. `typserif-mcp logout` removes it from your computer. Delete the key in Typserif too, so it stops working everywhere.

You can also use a key you created yourself: set `TYPSERIF_URL` and `TYPSERIF_API_KEY` in the `env` of the client instead of logging in.

### Several servers

Each login is saved as a profile. Log in once for each server, and switch between them:

```bash
typserif-mcp login typst.example.com --profile work
typserif-mcp login localhost:3000 --profile home
typserif-mcp profiles
typserif-mcp use work
```

| Command | What it does |
|---|---|
| `login [address] --profile <name>` | Adds a profile and switches to it. Without `--profile`, the name comes from the address. Log in to a profile again to replace its key. |
| `profiles` | Shows every profile and marks the one in use. |
| `use <profile>` | Switches to a profile. |
| `logout [profile]` | Removes a profile, or the one in use. |

Restart your AI app after switching, or reconnect the MCP server in it. A server that is already running keeps its profile. The settings of the app stay the same, as long as they do not contain `--profile`, `TYPSERIF_PROFILE`, `TYPSERIF_URL` or `TYPSERIF_API_KEY`.

A login from version 0.1.1 or earlier becomes a profile by itself.

To use several servers at the same time, add each profile to your AI app under its own name:

```bash
claude mcp add --scope user typserif-work -- typserif-mcp --profile work
claude mcp add --scope user typserif-home -- typserif-mcp --profile home
```

### Docker

With Docker instead of Rust, build the image with `docker build -t typserif-mcp .` and use:

```json
{
  "mcpServers": {
    "typserif": {
      "command": "docker",
      "args": ["run", "--rm", "-i", "-e", "MCP_TRANSPORT=stdio", "-e", "TYPSERIF_URL", "-e", "TYPSERIF_API_KEY", "typserif-mcp"],
      "env": {
        "TYPSERIF_URL": "https://typst.example.com",
        "TYPSERIF_API_KEY": "td_your_api_key_here"
      }
    }
  }
}
```

## Run it as a web server

This is for ChatGPT, Claude and Gemini on the web, and for several people. You need a domain such as `mcp.example.com` that points to your server.

```bash
curl -fsSLO https://raw.githubusercontent.com/sudotea/typserif-mcp/main/docker-compose.yml
curl -fsSL -o .env https://raw.githubusercontent.com/sudotea/typserif-mcp/main/example.env
```

Fill in `.env`:

```bash
TYPSERIF_URL=https://typst.example.com
MCP_PUBLIC_URL=https://mcp.example.com
MCP_SECRET=          # the output of: openssl rand -hex 32
```

Then start it:

```bash
docker compose up -d
```

The server listens on `127.0.0.1:8080`. Web apps need HTTPS, so send `mcp.example.com` to it with your reverse proxy or a Cloudflare Tunnel. The proxy has to pass on the `Host` and `Authorization` headers, which most do by default.

Add `https://mcp.example.com/mcp` in your AI app and choose OAuth. See the [Typserif docs](https://sudotea.github.io/Typserif/guide/mcp/) for each app. `/health` answers `ok` while the server runs.

### Signing in

1. The app opens a page on this server.
2. You get a code in Typserif, where you choose what the app may do, and enter it on the page.
3. The app is connected with its own key. Delete that key in Typserif to disconnect it.

Everyone signs in with their own Typserif account. Your key is not stored on this server: it is encrypted inside the token that the app keeps. Keep `MCP_SECRET` private, and keep it the same. Changing it disconnects every app.

People can only sign in from ChatGPT, Claude, Gemini and apps on their own computer, so a made-up app cannot ask for access. Add others with `MCP_SIGN_IN_HOSTS`.

### API keys

Clients that can send headers may use a Typserif API key instead of signing in:

```json
{
  "mcpServers": {
    "typserif": {
      "type": "http",
      "url": "https://mcp.example.com/mcp",
      "headers": { "Authorization": "Bearer td_your_api_key_here" }
    }
  }
}
```

To work in a team's drive, add the header `X-Workspace` with the team id.

Never open the server to a network without HTTPS, because keys are sent with every request. Several copies behind a load balancer need the same `MCP_SECRET`, and have to send one person to the same copy while they sign in.

## Tools

Agents only see the tools their key can use.

| Scope | Tools |
|---|---|
| Any | `whoami` |
| `read` | `list_items`, `search`, `read_text`, `get_project`, `list_versions`, `read_version` |
| `read` or `render` | `check` |
| `render` | `render_page`, `render_code` |
| `read` or `review` | `list_comments`, `list_suggestions` |
| `review` | `add_comment`, `reply_to_comment`, `update_comment`, `delete_comment`, `suggest_change` |
| `review` or `edit` | `decide_suggestion` |
| `edit` | `create_document`, `edit_text`, `replace_text`, `create_project`, `create_from_template`, `create_project_file`, `upload_file`, `move_project_file`, `delete_project_file`, `set_main_file`, `save_version`, `restore_version` |
| `git` | `git_import`, `git_changes`, `git_pull`, `git_push` |

`edit_text` also needs `read`, because it looks up the quoted text. Finding project files by path needs `read` too.

- Agents change text by quoting it. If the quote is missing or appears more than once, nothing changes.
- Edits merge into open documents, so people who are typing keep their work.
- Edits report compile errors with their file and line.
- Long texts are read in parts of 400 lines.

## Settings

| Variable | Default | What it does |
|---|---|---|
| `TYPSERIF_URL` | from `login` | Address of your Typserif server. Required with `http` or `TYPSERIF_API_KEY`. |
| `MCP_TRANSPORT` | `stdio` | `stdio` for one client on this computer, `http` for a shared server. The Docker image uses `http`. |
| `TYPSERIF_API_KEY` | from `login` | The key to use. Ignored with `http`. |
| `TYPSERIF_PROFILE` | the one in use | The profile to use, like `--profile`. Ignored with `http`. Cannot be combined with `TYPSERIF_API_KEY`. |
| `TYPSERIF_WORKSPACE` | | Team id, to work in a team's drive with `stdio`. |
| `MCP_SCOPES` | all | Tools to offer, such as `read,review`. Keys cannot use more than this. |
| `MCP_HOST`, `MCP_PORT` | `127.0.0.1`, `8080` | Where `http` listens. The Docker image listens on `0.0.0.0`. |
| `MCP_PUBLIC_URL`, `MCP_SECRET` | | Let people sign in from web apps. Set both or neither. The secret needs at least 32 characters. |
| `MCP_SIGN_IN_HOSTS` | | More app hosts people may sign in from, besides ChatGPT, Claude and Gemini. |
| `TYPSERIF_PUBLIC_URL` | `TYPSERIF_URL` | Address people use for Typserif, if `TYPSERIF_URL` only works inside your network. |
| `MCP_ALLOWED_HOSTS` | local names and `MCP_PUBLIC_URL` | Names clients may reach the server by, separated by commas. |
| `MCP_ALLOWED_ORIGINS` | none | Web pages that may call the server, such as `https://app.example.com`. |
| `TYPSERIF_TIMEOUT_SECONDS` | `150` | How long to wait for Typserif. |
| `MCP_MAX_BODY_MB` | `10` | Largest request. |
| `RUST_LOG` | `typserif_mcp=info,rmcp=warn` | What to log. Keys and document text are never logged. |

## Safety

- Typserif checks every request. This server cannot do more than the key can.
- A shared server never uses your saved login or `TYPSERIF_API_KEY`. Requests without their own key are refused. Do not put a proxy in front that adds your key to every request, because anyone who finds the address could then use it.
- Documents can contain text written to mislead an agent. Give it a key with `review` instead of `edit` when people should decide on changes, and limit the key to what the agent needs.
- Changes show the name of the key in Typserif, and administrators find them in the audit log.

## Development

```bash
cargo test
cargo clippy --all-targets
```

To release, change the version in `Cargo.toml` and push a tag such as `v0.1.0`. GitHub then builds the programs and the Docker image.

`src/tools` has one file for each group of tools, `src/profiles` saves logins and switches between them, and `src/sign_in` lets web apps sign in. `src/api.rs` sends requests to Typserif, and `src/http.rs` is the HTTP server.

## License

[Apache 2.0](LICENSE)
