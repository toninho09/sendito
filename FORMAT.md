# Sendito file formats

A Sendito collection is a plain directory that you can keep in git. Every saved
request is one TOML file; every directory is a folder in the sidebar tree.

```
my-api/
├── .gitignore                    # sendito init adds the local files below
├── .sendito/
│   ├── config.toml               # project settings (versioned)
│   ├── collection.toml           # collection-level variables (versioned)
│   ├── environments/
│   │   ├── local.toml            # selectable environments (versioned)
│   │   └── staging.toml
│   ├── lua/                      # Lua function catalog, *.lua (versioned)
│   ├── secrets.toml              # local secret values      (gitignored)
│   ├── cookies.toml              # per-environment cookie jar (gitignored)
│   ├── cookies.lock              # cookie jar lock (gitignored)
│   ├── session.toml              # open tabs, drafts, layout (gitignored)
│   ├── history.jsonl             # sent requests, masked    (gitignored)
│   ├── history/                  # HTTP responses of history entries, masked (gitignored)
│   ├── profiles.jsonl            # execution profiles       (gitignored)
│   └── audit.jsonl               # production audit log     (gitignored)
├── folder.toml                   # optional: settings every request inherits
├── Users/
│   ├── folder.toml               # optional: settings the requests of Users inherit
│   ├── list users.toml           # a request: the file name is its name
│   ├── list users.examples/      # optional: its saved example responses
│   │   └── 200-ok.toml
│   └── create user.toml
└── health.toml
```

* The collection root is the directory that contains `.sendito/`. `sendito` with
  no argument searches upward from the current directory.
* Every `*.toml` file under the root whose first keys include `kind = "http"`,
  `"grpc"`, `"websocket"`, `"sse"`, `"mqtt"` or `"mcp"` is a request. Other `.toml` files (e.g. `Cargo.toml`) are ignored.
* Hidden entries (starting with `.`) and the directories listed in
  `[collection] ignore` are skipped. Folders that only contain unrelated files are
  hidden; empty folders are shown (they are folders you created).
* Items are sorted folders first, then by name (case-insensitive, `req 2` before `req 10`).
* Names cannot be empty, start with `.`, or contain `/`, `\` or control characters.
  A request cannot be named `folder`: `folder.toml` holds the folder settings
  (see [Folder settings](#folder-settings)). A folder name cannot end in
  `.examples`: such a directory holds the saved examples of the request with
  the same name (see [Saved examples](#saved-examples)); the tree does not show it.

## Description

Every request kind and every `folder.toml` can hold a `description`: Markdown
text for people (CommonMark, with tables, task lists and strikethrough). The
Docs tab edits it and shows it rendered; the root `folder.toml` holds the
description of the collection. It is never sent on the wire, a request does
not inherit the description of its folders, and the curl and `.http` exports
leave it out. Sendito writes it after the request's top-level keys
(`kind`, `method`, `url`, …) and before its first table.

## Retry

Every request kind can set two keys in its `[options]` table. Only
`sendito run` reads them; a send in the UI goes once.

```toml
[options]
retry = 2                  # send again up to 2 times after an error or a failed assertion
retry_interval_ms = 500    # the wait before each retry; default 1000
```

A retry starts from the same variables as the first attempt. The variables
that a request extracts and the result in the report come from the last
attempt. `sendito run --retry N` replaces `retry` for every request of the run.
Sendito writes the two keys last in `[options]`, and only when they are set.

## Canonical form

Sendito writes files in one canonical layout: keys in the order shown below,
defaults omitted, one blank line between tables, `'''` literal strings for
multi-line text (or `"""` with escapes when the text contains `'''`, a carriage
return, a control character or ends with `'`). Saving a request that has not
changed never rewrites its file, so re-saving produces byte-identical files and
hand-written formatting survives until the request is actually edited.

## Variables

Any string field may contain `{{name}}` placeholders (spaces inside the braces
are allowed: `{{ name }}`). Names use letters, digits, `_`, `-` and `.`.

Lookup order, last wins:

1. collection variables (`.sendito/collection.toml`)
2. the active environment (`.sendito/environments/<name>.toml`)
3. the variables of the request's folders (`folder.toml`), the collection root
   first and the request's own folder last
4. runtime variables set by scripts (pre-request `set`, post-response `extract`,
   and `vars.set` in Lua scripts)

A variable's value may itself contain `{{other}}` placeholders (resolved up to
8 levels; cycles stay unresolved). Built-in dynamic variables, generated once per
send:

| Name | Value |
|---|---|
| `{{$uuid}}` | random UUID v4 |
| `{{$timestamp}}` | Unix time, seconds |
| `{{$timestampMs}}` | Unix time, milliseconds |
| `{{$isoTimestamp}}` | current UTC time, RFC 3339 |
| `{{$randomInt}}` | random integer 0–1000 |
| `{{$processEnv.NAME}}` | value of `NAME` in the environment of the Sendito process; a secret; unresolved when `NAME` is not set or is not UTF-8 |

Unresolved placeholders are highlighted in red in the editor. Sending a request
with unresolved placeholders asks for confirmation; if you confirm they are sent
literally. `sendito run` refuses unless `--allow-unresolved` is given.

### Functions

A placeholder may call a function: `{{ $name(argument, ...) }}`. An argument
is a `'literal'` (it ends at the next `'`; there is no escape), a number (`8`,
`-1`), a variable name (`user_id`, `$uuid`, `$processEnv.NAME`) or another
call. The call stays on one line and calls nest up to 8 levels.

```toml
message = '''
{
  "id": "{{ $uuidBytes(user_id) }}",
  "request_id": "{{ $uuidBytes($uuid) }}",
  "fixed": "{{ $uuidBytes('1b4e28ba-2fa1-11d2-883f-0016d3cca427') }}",
  "digest": "{{ $hexBytes($sha256(payload)) }}"
}
'''
```

Bytes come out as standard base64, the JSON form of a protobuf `bytes` field.
A function that reads bytes takes standard or URL-safe base64, with or without
padding. Times come out in RFC 3339, UTC. `{{ $uuidBytes($uuid) }}` uses the
same UUID as `{{$uuid}}` in the same send. The in-app help (F1, `Tab`) lists the same
functions with their arguments.

| Function | Value |
|---|---|
| `$uuidBytes(uuid)` | the 16 bytes of a UUID, base64; hyphens are optional, any case |
| `$uuidFromBytes(base64)` | the UUID text of 16 bytes (lowercase, with hyphens) |
| `$uuidV5(namespace, name)` | the name-based UUID v5: `namespace` is a UUID, `name` the text |
| `$uuidV7()` | a time-ordered UUID v7; random |
| `$ulid()` | a ULID (26 Crockford base32 characters); random |
| `$hexBytes(hex)` | the bytes of an even number of hex digits, base64 |
| `$bytesHex(base64)` | the bytes in lowercase hex |
| `$base64(text)` | standard base64 of the UTF-8 text |
| `$base64Url(text)` | URL-safe base64 of the UTF-8 text, no padding |
| `$base64Decode(base64)` | the decoded text; the bytes must be UTF-8 |
| `$hex(text)` | lowercase hex of the UTF-8 text |
| `$urlEncode(text)` | the text percent-encoded as a query component |
| `$md5(text)`, `$sha1(text)`, `$sha256(text)`, `$sha512(text)` | the lowercase hex digest |
| `$hmacSha256(key, text)`, `$hmacSha256Base64(key, text)` | the HMAC-SHA256 of the text, in lowercase hex or in base64 |
| `$timeAdd(time, duration)` | an RFC 3339 time plus a duration such as `90s`, `1h30m` or `-2d` (units `ms`, `s`, `m`, `h`, `d`) |
| `$isoFromUnix(seconds)`, `$unixFromIso(time)` | Unix seconds to an RFC 3339 time, and back |
| `$upper(text)`, `$lower(text)`, `$trim(text)` | the text in upper case, in lower case, without the spaces at the ends |
| `$len(text)` | the length of the UTF-8 text in bytes |
| `$jsonEscape(text)` | the text as it is written inside a JSON string, without the quotes |
| `$jsonString(text)` | the text as a JSON string, with the quotes |
| `$replace(text, from, to)` | the text with every `from` replaced by `to` |
| `$substr(text, start, length)` | `length` characters from character `start` (0 is the first) |
| `$padLeft(text, length, char)` | the text with `char` added on the left up to `length` characters |
| `$default(name, fallback)` | the first argument, or the fallback when the first does not resolve |
| `$randomInt(min, max)` | a random integer from `min` to `max`, both included; random |
| `$randomHex(length)`, `$randomString(length)` | random lowercase hex digits, or random ASCII letters and digits; random |

A random function gives one value per call text for the whole send: two
`{{$randomHex(8)}}` in a request are the same value, and the history shows it.
`{{$randomHex(8)}}` and `{{$randomHex(16)}}` are different calls. A count or
a length is at most 1 MiB.

An unknown function, a wrong number of arguments, an unresolved argument or a
bad value (`$uuidBytes('abc')`) leaves the placeholder unresolved. The
confirmation before a send and the refusal of `sendito run` give the reason
after the placeholder, for example `{{ $uuidBytes('abc') }} ("abc" is not a
UUID)`; a secret in the reason is masked.

The editor and the first check of a send know the variable names, not the
secret values. They do not run a call with a secret argument or a Lua call:
such a call counts as defined. After the values load, the send runs the calls
and asks before it sends a call that fails ("Functions not resolved"), with
the reason. The value of
a call is a secret when an argument is a secret. Masking finds a secret as
sent, JSON-escaped or percent-encoded, not in a base64 or hex form.

`{{ $lua.name(argument, ...) }}` calls a function of your Lua catalog, with
the same argument rules; see "Lua function catalog".

### Values asked at send time

Two calls get their value from the user when the request is sent. Every
argument is a `'literal'`.

| Call | Value |
|---|---|
| `$prompt('Label')` | the text typed for `Label` |
| `$prompt('Label', 'secret')` | the same, typed without echo; the value is a secret |
| `$select('Label', 'a', 'b', ...)` | the option chosen for `Label` |

```toml
url = "{{base_url}}/orders/{{ $prompt('Order ID') }}?mode={{ $select('Mode', 'sandbox', 'live') }}"

[[headers]]
name = "X-OTP"
value = "{{ $prompt('OTP', 'secret') }}"
```

* The label is the question: every call with the same label gets one value
  per send. A call can be in any field, in a variable value the request uses
  and in a pre-request row.
* **TUI**: the send asks one question per label, one dialog after the other,
  then sends. Esc cancels the send. The dialog suggests the last value of a
  label that is not a secret; `.sendito/session.toml` keeps it
  (`prompt_values`). A watch asks once and uses the answers for every repeat.
* **`sendito run`**: `--prompt 'Label=value'` answers (repeat it for several
  labels). A label with no flag asks on the terminal (a `$select` lists its
  options by number). With no terminal (CI), the request is not sent: exit
  code 3, and the message names the `--prompt` flag to add. A folder run asks
  each label once. A value that is not an option of its `$select` is refused.
* The request file and the history keep the call, not the value.

### Values from another response

`$response('Folder/request', '$.json.path')` gives a value from the body of
the last response of another saved HTTP request: the path is relative to the
collection root, without `.toml`, and the JSONPath reads the body as an
extract does (one match as its text, several as a JSON array). Every argument
is a `'literal'`.

```toml
[auth]
type = "bearer"
token = "{{ $response('Auth/login', '$.token') }}"
```

A third argument is the policy: when the request is sent first.

| Policy | The dependency is sent |
|---|---|
| `if_missing` (default) | when no response is kept |
| `if_older:<seconds>` | when no response is kept or the kept one is older |
| `always` | before every send |
| `never` | never: with no kept response, the send stops |

* The kept response is the last response of the request in the same
  environment: first one of this session (the TUI, or one `sendito run`),
  then the newest history entry that kept a response (`[history]
  max_body_kb`).
* A dependency is sent with its own folders and the environment, the
  collection variables and the runtime variables of the send; the folder
  variables of the request that depends on it do not apply. Its scripts run,
  and the variables they set go to the runtime variables. The history records
  it as a send.
* The value is always a secret: it is masked on screen, in the history and in
  the exports.
* The send stops with the reason when the request does not exist or is not
  HTTP, when the dependencies form a cycle or nest deeper than 8, when the
  dependency has unresolved variables or uses `$prompt` / `$select`, when it
  fails, or when the JSONPath has no match.
* The Results tab (gRPC: Log) and `sendito run` (a `log:` line) say where each
  value came from: `dependency Auth/login: sent (200 OK, 120 ms)`, the
  response of this session, or the history entry with its time.

## HTTP request

```toml
kind = "http"
method = "POST"                 # any token; default GET
url = "{{base_url}}/users"      # no scheme → http://
description = '''
Creates a user. **Markdown**, shown in the Docs tab.
'''                             # optional; never sent

[options]                       # whole table optional
timeout_ms = 5000               # default: [http] timeout_ms from config (30000)
follow_redirects = false        # default true (up to 10 hops)
verify_tls = false              # default true
cookies = true                  # optional: defaults to [http] cookie_jar (false)
retry = 2                       # optional, every kind: see Retry
retry_interval_ms = 500

[[params]]                      # query parameters, appended to the URL
name = "q"
value = "café"
enabled = false                 # default true; disabled rows are kept but not sent

[[headers]]
name = "X-Request-Id"
value = "{{$uuid}}"
enabled = true

[auth]                          # optional: no [auth] inherits the folder's auth; one of:
type = "bearer"                 # inherit | none | basic | bearer | apikey | jwt
token = "{{token}}"             #   | oauth | digest | awsv4 (these three: HTTP only)
# type = "basic"   → username, password   (Authorization: Basic base64(user:pass))
# type = "apikey"  → key, value, in = "header" | "query"
# type = "oauth"   → name = "identity" from [oauth.<identity>]
# type = "digest"  → username, password   (answers the server's Digest challenge)
# type = "awsv4"   → access_key, secret_key, session_token (optional), region, service
# type = "jwt"     → algorithm = "HS256" | "HS384" | "HS512" | "RS256" | "ES256",
#                    secret (HS*) or private_key (a PEM file, relative to the
#                    collection), claims (JSON object text), expires_in_s (optional)

[body]                          # optional; one of:
type = "json"
text = '''
{"name": "Ana"}
'''
# type = "raw"        → content_type, text
# type = "form"       → [[body.fields]] name, value, enabled
# type = "multipart"  → [[body.parts]] name, value | file, filename, content_type, enabled
# type = "file"       → path, content_type
# type = "graphql"    → query, variables (JSON object text), operation_name

[[scripts.pre]]                 # set a runtime variable before sending
var = "ts"
value = "{{$timestamp}}"

[[scripts.extract]]             # after the response: store a value
var = "token"
from = "jsonpath"               # a source of "Script sources" below
expr = "$.access_token"         # what to read in the source; omitted for status
secret = true                   # mask the value in the UI and history

[[scripts.assert]]              # after the response: check a value
from = "status"                 # a source of "Script sources" below
op = "eq"                       # eq ne contains not_contains exists not_exists lt le gt ge matches
                                # (the Scripts tab shows == != contains !contains exists !exists < <= > >= matches)
value = "200"                   # omitted for exists / not_exists; may use {{variables}}

[scripts.lua]                   # Lua code; see "Lua scripts" below
pre = '''
request:set_header("X-Trace", vars.get("trace"))
'''
post = '''
test("status is 200", response.status == 200)
'''

[origin]                        # optional: written by `sendito import` for an
file = "spec.yaml"              # OpenAPI/Swagger import; see "Import origin"
method = "GET"
path = "/orders/{id}"
operation = "getOrder"          # only when the spec has an operationId
```

### Import origin

An HTTP request imported from an OpenAPI or Swagger spec carries an
`[origin]` table. `file` is the spec path relative to the collection root
(outside the root: an absolute path). `method` and `path` are the operation's
HTTP method and the path as the spec writes it (`{id}`, not `{{id}}`).
`operation` is the spec's `operationId`, and is absent when the operation has
none. The origin is metadata: it never reaches the wire.

Importing the same file again matches each stored request of that file by
`operation` when both have one, else by `method` and `path`; a request of
another spec file is not touched. The import refreshes the fields it
generates — the path of the URL, params, headers, body — and keeps every
field the user changed outside them, such as the description. A URL that no
longer has `{{baseUrl}}` is the user's and stays as written. A stored request
the spec no longer has stays on disk; the import report lists it under "Needs
action".

### Script sources

`[[scripts.extract]]` and `[[scripts.assert]]` read one value from the
response. `from` names the source and `expr` selects inside it. A source with
no value (no match, a phase that was not measured) is missing: `exists` fails
and `not_exists` passes.

| `from` | `expr` | Value |
|---|---|---|
| `jsonpath` | a JSONPath | one match as text (strings unquoted); several matches as a JSON array |
| `header` | a header name (any case) | the first header with that name |
| `status` | not used | the status code |
| `time` | `total` (or omitted), `ttfb`, `dns`, `connect`, `tls`, `download` | the phase in milliseconds, with at most 3 decimals |
| `size` | `total` (or omitted), `body`, `headers` | bytes; `body` is the decompressed body, `headers` counts `name: value` plus 4 per header |
| `hash` | `md5`, `sha1`, `sha256`, `sha512` | the lowercase hex digest of the decompressed body |
| `xpath` | an XPath 3.1 expression | the string value of one item; several items as a JSON array. The body must be XML |
| `regex` | a regular expression (Rust `regex` syntax) | capture group 1 of the first match, or the whole match without a group; applied to the body as text |
| `cookie` | a cookie name (exact case) | the value of the last `Set-Cookie` with that name in this response, with or without the cookie jar. The value is a secret |

Only HTTP and GraphQL measure the `time` phases; the other kinds give
`total` alone: gRPC to the final status, WebSocket to the close, SSE and MQTT
to the end of the stream, MCP to the tool result. `size` and `hash` read the
body the request kind gives to scripts (the last message for gRPC, the last
text frame for WebSocket, the last event data for SSE, the last payload for
MQTT, the result object for MCP) and the headers it gives to `header`.

### Lua scripts

`[scripts.lua]` holds code in [Lua 5.4](https://www.lua.org/manual/5.4/):
`pre` and `post`, both optional. A blank script is not written. The order of
one send is:

1. the `[[scripts.pre]]` rows (folders first, then the request);
2. the `pre` scripts (folders first, then the request);
3. resolution and the send;
4. `[[scripts.extract]]`, then `[[scripts.assert]]`;
5. the `post` scripts (folders first, then the request).

The scripts of one phase share one Lua state: a global that one script sets
is visible to the next. The Sendito variables are shared by both phases.

| Name | In | What it does |
|---|---|---|
| `vars.get(name)` | pre, post | the resolved value as a string, or `nil` when the variable is not defined |
| `vars.has(name)` | pre, post | `true` when the variable is defined |
| `vars.set(name, value)` | pre, post | sets a runtime variable; a number is written as Lua writes it, a table as JSON; `nil` is an error |
| `vars.set_secret(name, value)` | pre, post | the same, as a secret |
| `render(text)` | pre, post | `text` with its `{{variables}}` resolved, dynamic ones included |
| `hash(algo, text)` | pre, post | the lowercase hex digest: `md5`, `sha1`, `sha256`, `sha512` |
| `base64_encode(text)`, `base64_decode(text)` | pre, post | standard base64 |
| `json_parse(text)`, `json_stringify(value)` | pre, post | JSON text to a Lua value and back; `null` is `nil`, object keys are sorted |
| `print(...)` | pre, post | a line of script output (the values joined with a tab), secrets masked |
| `request.url` | pre | the URL (gRPC: the target); read and write |
| `request.method` | pre | HTTP only; read and write (written in upper case) |
| `request:header(n)`, `request:set_header(n, v)`, `request:remove_header(n)` | pre | headers (gRPC: metadata); names in any case |
| `request:param(n)`, `request:set_param(n, v)`, `request:remove_param(n)` | pre | query parameters (HTTP and SSE) |
| `request.body` | pre | the body text: HTTP JSON and raw text, the GraphQL query, the gRPC message, the WebSocket messages, the MCP arguments |
| `response.status`, `response.body` | post | the status the kind gives to scripts (see "Script sources") and the body bytes |
| `response:header(n)`, `response.headers` | post | one header, or a list of `{name = ..., value = ...}` |
| `response:json()` | post | the body parsed as JSON |
| `response:time(phase)` | post | a phase of the `time` source in milliseconds, or `nil` when it was not measured |
| `test(name, pass)` | post | a result next to the assertions, labelled `test: name` |

A member that the request kind does not have is an error, for example
`request:set_header` on MQTT or `request.body` on a form body. The values a
pre script writes are templates: `{{variables}}` in them are resolved at the
send. `set_header` replaces the first row with that name, enables it and
removes the other rows with that name; with no such row it adds one.

A value a script sets is a secret when `set_secret` sets it or when it holds
the value of a secret variable. In a `post` script, a value that holds a
cookie value or the OAuth access token of the send is a secret too, as for
`[[scripts.extract]]`, and `print` masks these values. An error in a `pre` script stops the send
with the message, the script (`request` or `folder <path>`) and the line, for
example `request script:3: no token`; the request is not sent. An error in a
`post` script is a failed test named after the script, and the next scripts
still run.

The Lua state loads the `string`, `table`, `math` and `utf8` libraries only:
there is no `io`, `os`, `package`, `debug` or `coroutine`, and `dofile`,
`loadfile`, `load`, `collectgarbage` and `string.dump` are removed. The
scripts cannot read files, open connections or start processes. One script
runs at most 10 000 000 Lua instructions, and the state holds at most 64 MiB.

The check for unresolved variables before a send runs the `pre` phase on a
copy first, so a variable that only a `pre` script sets is not reported. The
editor highlights it as undefined, because the editor does not run scripts.
The exports (`sendito curl`, `sendito http`, `:curl`, `:httpfile`) do not run
scripts either.

### Lua function catalog

The `*.lua` files in `.sendito/lua/` of the collection (versioned) and in
`lua/` next to the global `config.toml` (`~/.config/sendito/lua/`) are a
catalog of your Lua functions. A file defines global functions; a `local`
function stays private to its file.

```lua
-- .sendito/lua/orders.lua
function order_id(prefix, n)
  return string.format("%s-%05d", prefix, tonumber(n))
end
```

The global files load first, then the collection's; each directory in name
order. A file that loads later replaces a function with the same name, so the
collection's function wins. A file runs when it loads: it must only define
functions. A file that cannot be read, that has an error, or that changes a
Sendito name (`vars`, `render`, `print`, `hash`, `base64_encode`,
`base64_decode`, `json_parse`, `json_stringify`, `request`, `response`,
`test`) is left out with a warning (the status line, or `warning:` on the
command line).

**In scripts**, every phase runs the catalog files before its scripts, so the
functions are globals of the `pre` and `post` scripts and have all their
members. An error in a catalog file stops a `pre` phase with the file named,
for example `lua/orders.lua script:3: ...`; in a `post` phase it is a failed
test. A request without Lua scripts does not run the catalog.

**In templates**, `{{ $lua.order_id('order', 42) }}` calls the function with
the arguments as strings and gives `order-00042`. The return value becomes text
as in `vars.set`: a number as Lua writes it, a table as JSON. The function has
the libraries and the functions of the scripts except these: `vars.get`,
`vars.has` and `render` read the variables, `print` writes nothing, and
`vars.set`, `vars.set_secret`, `request`, `response` and `test` do not exist.
A `render` that leaves a placeholder unresolved is an error.

- `nil`, an error or an unknown function leaves the placeholder unresolved.
- The value is a secret when an argument is a secret or when the function read
  a secret with `vars.get` or `render`.
- A call gives one value per call text for the whole send, as a random
  function does (`math.random` exists).
- The calls of one send share one Lua state: the catalog files run once, before
  `vars` exists, and a global that a function sets is visible to the next call
  of the same send. Each call starts a new instruction budget.
- The editor shows a function that the catalog does not define as undefined.
  It does not run the function (see "Functions"). It reads the catalog again
  at most 2 seconds after a file in a catalog directory changes, and the status
  line says "Lua catalog reloaded" or names the file that failed.

### What goes on the wire

Sendito sends exactly what the request defines, plus what HTTP framing requires.
The `pre` Lua scripts are part of the request: what they set or remove counts
as defined by the file. A `$response` call can send the request it names
first, exactly as that file defines it ("Values from another response"). In
detail:

* **Method and URL**: the method is upper-cased. The URL is used as written
  (characters that are not allowed in a URL, such as spaces or non-ASCII, are
  percent-encoded by the URL parser). Enabled `[[params]]` are appended as
  `name=value` pairs joined by `&`, after any query already in the URL and before
  any `#fragment`. In parameter names and values these characters are
  percent-encoded: controls, non-ASCII, space, `"` `#` `%` `&` `'` `+` `<` `=` `>`
  `[` `\` `]` `^` `` ` `` `{` `|` `}`. Everything else (including `,` `/` `:` `?`
  `@` `!` `$` `(` `)` `*` `;`) is sent literally. An empty value is sent as `name=`.
* **Headers**: enabled `[[headers]]`. Over HTTP/1.1 header names are sent in
  Title-Case (`x-api-key` and `X-API-KEY` both go out as `X-Api-Key`; names are
  case-insensitive); HTTP/2 always sends lowercase names, as the protocol requires.
  Several headers with the same name are sent next to each other, in their file
  order; the order between different names may differ from the file. Values are sent as the bytes
  of the rendered text (UTF-8); line breaks are rejected.
* **Added headers**: `Host` and `Content-Length`/`Transfer-Encoding` (framing), and:
  * `Content-Type` from the body type when no enabled `Content-Type` header is
    defined: `application/json` (json, graphql), the body's `content_type` (raw, if not
    empty), `application/x-www-form-urlencoded` (form), the file's `content_type`
    or `application/octet-stream` (file), `multipart/form-data; boundary=…`
    (multipart — this one replaces a user `Content-Type`, because the boundary must
    match; a note is shown).
  * `Authorization` (basic, bearer, OAuth, JWT, AWS SigV4, Digest) or the API-key
    header, unless the request already defines a header with that name (the
    explicit header wins; a note is shown).
  * AWS SigV4 also adds `X-Amz-Date`, `X-Amz-Content-Sha256` (service `s3`
    only) and `X-Amz-Security-Token` (with a session token). The signature
    covers the method, the path, the query, `host`, `content-type` (when the
    request has one), every `x-amz-*` header and the SHA-256 of the body as
    it is sent. The path is encoded twice, except for `s3` (the AWS rule). A
    multipart body cannot be signed (its boundary is made at send time): the
    send stops with a message.
  * Digest: the first send goes without `Authorization`. When the answer is a
    `401` from the same origin with a `WWW-Authenticate: Digest` challenge
    (SHA-256 is preferred over MD5; `qop=auth` or none; `-sess` variants),
    the request is sent once more with the answer (`nc=00000001`, a random
    `cnonce`). The retry shares the request's timeout. A challenge with only
    `qop=auth-int` or another algorithm is not answered (a note says so).
  * JWT: signed at send time and sent as `Authorization: Bearer <token>`. The
    header is `{"alg": …, "typ": "JWT"}`; `expires_in_s` adds `iat` (now) and
    `exp` (now + seconds) to the claims. RS256 takes a PKCS#8 or PKCS#1 RSA
    key, ES256 a PKCS#8 P-256 key. gRPC sends it as `authorization` metadata,
    WebSocket in the handshake. A gRPC or WebSocket request with an `oauth`,
    `digest` or `awsv4` auth fails with a message.
  * `Accept: */*`, when no enabled `Accept` header is defined (added by the HTTP
    library; it cannot be turned off, see `docs/DEBT.md`).
  * `Cookie` from the environment's jar, only when enabled (see below).
  * Nothing else: no `User-Agent`, `Accept-Encoding` or `Referer` is added, and
    responses are never requested compressed.
* **Response decoding**: when the response arrives with `Content-Encoding:
  gzip`, `deflate` (zlib, with a raw-stream fallback) or `br`, the body is
  decompressed for display, extraction and assertions; the response
  border shows the encoding and the size it had on the wire. Sendito never
  sends `Accept-Encoding`, so this only decodes what the server chose to send.
  Any other coding (`zstd`, stacked codings) or a stream that does not decode
  cleanly is shown as received. The configured body-size limit applies to both
  received and decoded bytes; a truncated compressed stream is not decoded.
* **Bodies**:
  * json / raw: the rendered text as UTF-8, byte for byte (including line endings).
    A defined but empty body is sent with `Content-Length: 0`. `type = "none"` (or
    no `[body]`) sends no body; POST, PUT and PATCH then still carry
    `Content-Length: 0` (RFC 9110, section 8.6), other methods no `Content-Length`.
    A `Content-Length` or `Transfer-Encoding` header you define yourself is sent
    as written and nothing is added.
  * form: `name=value` pairs joined by `&`, encoded as `application/x-www-form-urlencoded`
    (space → `+`; letters, digits and `*-._` literal; everything else `%XX`).
  * multipart: one part per enabled entry. Text parts have no `Content-Type` unless
    `content_type` is set. File parts send the file's bytes with
    `filename` (default: the file's name) and `content_type` (default: guessed from
    the extension, else `application/octet-stream`).
  * file: the file's bytes.
* **Paths** in bodies are relative to the collection root; `~/` is expanded.
* **Redirects** (when followed, up to 10 hops) re-send the request to the
  `Location`; no `Referer` is added. A 301 or 302 answer to a POST, and a 303
  answer to anything but HEAD, turn the request into a GET without a body. A
  redirect to another origin (other scheme, host or port) does not carry
  authentication: `Authorization`, `Cookie` and the Auth tab's API-key header
  stay behind, as with curl without `--location-trusted`. A multipart body
  cannot be re-sent, so a 307 or 308 that would keep it is shown as received
  instead of being followed.

### SSE transport rules

The SSE transport adds `Accept: text/event-stream` only when no Accept
header exists. It uses the HTTP TLS, proxy and redirect rules. Its timeout ends
when the final response headers arrive, including after redirects. It requires
HTTP 200 and `Content-Type: text/event-stream` (parameters are allowed).
Only absent or `identity` Content-Encoding is accepted. It does not reconnect,
send Last-Event-ID or apply the server's retry interval. Events have a 1 MiB
limit. SSE is a separate request kind, not an HTTP body type.

### GraphQL body

`:graphqlschema` sends a separate POST introspection operation to the same URL.
It keeps the request's headers, query parameters, authentication and transport
options. The operation does not run request scripts or add history entries.
It does not change the draft method or body. The cache key uses the draft method
and resolved URL. Each command forces a refresh; a failed refresh removes the
old schema. Introspection includes deprecated fields and six `ofType` levels.

GraphQL uses an HTTP request with `[body] type = "graphql"`. It does not change
its method, URL, auth or options.

```toml
kind = "http"
method = "POST"
url = "{{base_url}}/graphql"

[body]
type = "graphql"
query = '''
query Lookup($id: ID!) { hero(id: $id) { name } }
'''
variables = '{"id":"{{id}}"}'
operation_name = "Lookup"
```

Every field supports placeholders. The wire body is compact JSON, in this order:
`query`, `variables`, `operationName`. Empty variables and operation name fields
are omitted. Variables must parse as a JSON object; otherwise the request stops
before any connection or token request. A single CLI run exits `3` for this error.
A draft can keep invalid variables text and reopen it unchanged.
`Content-Type: application/json` is added unless an enabled header overrides it.
The UI Body tab has Query, Variables and Operation name sections.

### Cookie jar

The cookie jar is opt-in via `[options] cookies = true` or `[http] cookie_jar = true`.
The request option overrides the configuration; `sendito run --no-cookies` disables
it for one run. Cookies are isolated by environment, with `_collection` used when
no environment is selected. Multiple matching cookies are sent as a `Cookie` header
appended after any explicit `Cookie` header, with longer paths first.

Cookies are stored in `.sendito/cookies.toml`, using a private file (0600 on Unix),
a cross-process lock and atomic replacement. `sendito init` adds the file to
`.gitignore`; older collections get `.sendito/.gitignore` entries when first
saved, and that file ignores itself so it never shows up as untracked.
In a git worktree, `git` must be available; writes fail if the cookie file is tracked
or not ignored. Session cookies persist
until deleted. `:cookies` lists cookies without values; `:cookies delete <number>`
deletes one, and `:cookies clear` deletes the active environment's jar.

Cookie parsing and matching follow RFC 6265 using the public suffix list; secure
cookies require HTTPS and public-suffix Domain attributes are rejected. When a
request follows redirects, **each hop gets the jar's `Cookie` header for its own
URL**: the cookies a redirect response sets are stored first, and a cookie whose
path or domain does not match the next URL is not sent there. A `Cookie` header
the request defines is not sent to another origin. Set-Cookie values and their
echoes are masked in the UI.

## gRPC request

```toml
kind = "grpc"
target = "{{grpc_host}}"         # host:port; https:// (or grpcs://) = TLS, http:// = plaintext
service = "acme.users.v1.Users"  # fully-qualified service name
method = "GetUser"
message = '''
{"id": "42"}
'''

[options]
tls = true                       # TLS when the target has no scheme; default false
verify_tls = false               # default true
deadline_ms = 2000               # sent as grpc-timeout and enforced by the client;
                                 # loading the schema and connecting are bounded
                                 # by [http] timeout_ms instead

[schema]                         # optional; default: server reflection
source = "files"                 # reflection | files
files = ["protos/users.proto"]   # relative to the collection root
import_paths = ["protos"]        # default: each file's directory

[[metadata]]
name = "x-request-id"            # keys are lower-cased; `-bin` keys take base64 values
value = "{{$uuid}}"

[auth]                           # same as HTTP; sent as metadata
type = "bearer"
token = "{{token}}"

[[scripts.assert]]               # status = the gRPC status code, header = response
from = "jsonpath"                #   metadata or trailers, jsonpath = the last message
expr = "$.user.name"
op = "eq"
value = "Ana"
```

* `message` is proto3 JSON (field names or JSON names; unknown fields are an
  error). For client-streaming and bidi methods a JSON **array** sends one message
  per element; in the UI, further sends on an open stream push more messages and
  `Ctrl+W d` ends the request stream.
* Schemas come from gRPC server reflection (v1, falling back to v1alpha) or from
  `.proto` files compiled in-process (no `protoc` needed). Well-known types
  (`google.protobuf.*`) are built in.
* Metadata is sent in file order; values must be printable ASCII unless the key ends
  in `-bin` (then the value is base64 and the decoded bytes are sent). The client
  also sends `content-type: application/grpc`, `te: trailers`,
  `user-agent: sendito/<version> tonic/<version>` and, with a deadline, `grpc-timeout`.

## SSE request

```toml
kind = "sse"
url = "{{base_url}}/events"

[options]
timeout_ms = 30000
deadline_ms = 5000
max_events = 10
follow_redirects = true
verify_tls = true
cookies = true

[[params]]
name = "topic"
value = "updates"

[[headers]]
name = "X-Client"
value = "sendito"

[auth]
type = "bearer"
token = "{{token}}"
```

The method is GET. SSE has no method or body field. Options are optional.
The opening timeout defaults to `[sse] timeout_ms = 30000`; the deadline starts
after opening. An absent deadline or event count imposes no such limit.
The event count is a maximum; zero ends immediately after opening.
Headers, auth, folder inheritance and scripts use the HTTP rules.
End scripts use the last event data, the opening status and response headers.
Session end, deadline, maximum count and server EOF are successful outcomes.
Transport/validation errors fail the session. A failed assertion fails a run.
Draft/session/history files preserve the `sse` kind.

curl exports use `-N`. Exports omit the opening timeout because curl's total
timeout and the .http client's timeout do not have the same meaning.

## MQTT request

```toml
kind = "mqtt"
url = "mqtts://{{broker}}"       # mqtt:// = TCP (port 1883), mqtts:// = TLS (port 8883)
client_id = "sensor-1"           # optional: empty generates sendito-<8 hex>
username = "{{mqtt_user}}"       # optional: wins over [auth] basic
password = "{{mqtt_password}}"
protocol = "5"                   # "3.1.1" (default) or "5"
clean_session = false            # default true (v5: clean start)
keep_alive_s = 30                # default 60

[options]
timeout_ms = 10000               # wait for CONNACK (omit: [mqtt] timeout_ms)
deadline_ms = 60000              # optional: ends the session
verify_tls = true                # default true

[[subscriptions]]                # subscribed in file order after CONNACK
topic = "sensors/+/temperature"  # + and # wildcards
qos = 1                          # 0 (default), 1 or 2
enabled = true                   # default true

[[publish]]                      # sent in file order after every SUBACK
topic = "sensors/kitchen/set"
payload = '{"on": true}'         # UTF-8 text
qos = 2
retain = true                    # default false

[[publish]]
topic = "raw"
payload_base64 = "AAEC/w=="      # bytes; set payload or payload_base64, not both

[last_will]                      # optional: the broker sends it on an ungraceful close
topic = "status/sensor-1"
payload = "offline"              # or payload_base64
qos = 1
retain = true

[auth]                           # inherit (default), none or basic only
type = "basic"
username = "ana"
password = "{{mqtt_password}}"

[[scripts.assert]]               # status = 0 (CONNACK accepted); header = connack,
from = "jsonpath"                #   session-present; jsonpath = the last payload
expr = "$.celsius"
op = "lt"
value = "30"
```

* The URL is `mqtt://host[:port]` or `mqtts://host[:port]`. A URL without a
  scheme uses `mqtt://`. The URL has no path, query, fragment or credentials.
  IPv6 hosts go in brackets (`mqtt://[::1]:1883`).
* An empty `client_id` sends `sendito-` and 8 random hex digits, new for each
  session.
* Credentials: when `username` is set, `username` and `password` are sent. When
  it is empty, a Basic auth (the request's own, or the one it inherits from a
  folder) gives them. Other auth kinds stop the session before it connects; the
  file still opens, so the auth can be changed.
* Folder scripts and auth apply. Folder headers do not apply, because MQTT has
  no headers; the CLI and the Log tab show a note when a folder sets headers.
* Every text field may hold `{{placeholders}}`. A `payload_base64` value is
  decoded after its placeholders are rendered.
* A deadline, a disconnect and a cancel end the session. Without a deadline the
  session runs until a disconnect or a cancel. A refused CONNACK, a TLS error,
  a CONNACK timeout and a transport error fail the session.
* End scripts run only when the broker accepted the connection. They see
  `status` = 0, the headers `connack: Connection Accepted` and
  `session-present: true|false`, and the last payload received as the body.
* In the UI, Send on an open session publishes the selected row of the Publish
  tab; `Ctrl+W d` disconnects and `Ctrl+W x` cancels.
* MQTT requests have no curl or `.http` export.

### What goes on the wire

One TCP connection, with TLS for `mqtts://`. TLS uses the same `[http.tls]`
material as HTTP (custom CA, client certificate) and `[options] verify_tls`.
No proxy is used and MQTT over WebSocket is not available (`docs/DEBT.md`).

1. CONNECT with the protocol level (4 for 3.1.1, 5 for v5), the clean
   session (v5: clean start) flag, the keep-alive, the client ID, the Last Will
   when `[last_will]` is set, and the user name and password when there are
   credentials. v5 sends no properties.
2. After CONNACK: one SUBSCRIBE for each enabled subscription, in file order.
   A topic filter where `+` or `#` does not fill a whole level, or where `#`
   is not the last level, stops the session before it connects.
3. After the SUBACK of every subscription: one PUBLISH for each `[[publish]]`,
   in file order, with the QoS and retain flag of the row. The payload is the
   UTF-8 text, or the decoded `payload_base64` bytes. A subscription that the
   broker refuses (SUBACK failure code) shows "subscription refused" in the
   log and on stderr. The session continues.
4. The QoS 1 and 2 acknowledgements (PUBACK, PUBREC, PUBREL, PUBCOMP) and
   PINGREQ follow the protocol.
5. A deadline or a disconnect sends DISCONNECT, so the broker drops the Last
   Will. A cancel closes the connection without DISCONNECT, so the broker
   publishes the Last Will.

There is no automatic reconnect.

## WebSocket request

```toml
kind = "websocket"
url = "wss://{{host}}/chat"      # ws:// = plaintext, wss:// (or https://) = TLS
subprotocols = ["chat.v2", "chat"] # sent as Sec-WebSocket-Protocol, in order

messages = '''
[
  "hello",
  { "binary": "AAEC" }
]
'''

[options]
timeout_ms = 10000               # handshake timeout, in ms (omit: [websocket] timeout_ms)
deadline_ms = 60000              # optional: ends the whole session
verify_tls = true                # default true
tls = false                      # TLS when the URL has no scheme
cookies = false                  # replay the cookie jar in the handshake

[[headers]]
name = "origin"
value = "https://app.example"

[auth]                           # same as HTTP, except OAuth
type = "bearer"
token = "{{token}}"

[[scripts.assert]]               # status = the close code; header = handshake headers;
from = "jsonpath"                #   jsonpath = the last text frame received
expr = "$.ok"
op = "eq"
value = "true"
```

* `messages` is JSON text: an array of strings (text frames) and
  `{ "binary": "base64" }` objects (binary frames), or one such value alone. An
  empty array sends nothing. Every string may hold `{{placeholders}}`, rendered
  when the session opens (like the gRPC message and MCP arguments). It is stored
  and read as written — a half-typed document is a valid file — and rejected only
  when the session opens.
* A URL without a scheme uses `[options] tls`. `http://` and `https://` are
  accepted and mean `ws://` and `wss://`.
* In the UI, Send on an open session pushes the message editor's content as one
  frame; `Ctrl+W d` starts the close handshake and `Ctrl+W x` aborts it.

### GraphQL subscriptions

A `[graphql]` table makes the session run one GraphQL operation (usually a
subscription) over the GraphQL protocol instead of sending `messages`. A file
with both `[graphql]` and `messages` is refused.

```toml
kind = "websocket"
url = "wss://{{host}}/graphql"

[graphql]
query = "subscription OnTick($n: Int) { tick(n: $n) }"
variables = '''{"n": 3}'''        # optional JSON object
operation_name = "OnTick"         # optional
protocol = "graphql-transport-ws" # the default; "graphql-ws" is the legacy
                                  # subscriptions-transport-ws protocol
init_payload = '''{"token": "{{token}}"}'''  # optional connection_init payload
```

All the text fields hold `{{placeholders}}`. The scripts read the payload of
the last result (`next`, legacy `data`) as the body: `$.data.tick`. The status
is the close code. `:graphqlschema` asks the HTTP equivalent of the URL
(`wss://` → `https://`) for the schema, with the request's headers and auth.

### What goes on the wire

The handshake is one HTTP/1.1 request: `GET <path> HTTP/1.1` with `Host`,
`Connection: Upgrade`, `Upgrade: websocket`, `Sec-WebSocket-Version: 13`, a
random `Sec-WebSocket-Key` (both are written by the library), the configured
`[[headers]]` in file order, `Sec-WebSocket-Protocol` when `subprotocols` is set,
and the auth header the request defines (`Authorization`, or the API key header
or query parameter). No `permessage-deflate` is offered, so frames are never
compressed. Redirects are not followed. A cookie jar that is enabled adds one
`Cookie` header, and the response's `Set-Cookie` headers are stored.

Frames carry exactly what the request defines: text frames the UTF-8 of the
message, binary frames the decoded base64. Pings from the server are answered
with a pong carrying the same payload (RFC 6455). The client closes with code
1000 and waits at most 5 s for the peer's close answer before reporting the
connection as dropped (1006). A session deadline (`[options] deadline_ms`) ends
the session the same way, with a `deadline of N ms reached` reason, so the close
code stays 1000. The close code and reason are the `status` and the assertion
`value` source for scripts, and the last text frame received is the body.

`[http] proxy` applies when it is an `http://` or `https://` URL (tunnelled with
`CONNECT`, credentials from the URL sent as `Proxy-Authorization`). An `https://`
proxy is itself reached over TLS, verified against `[http.tls] ca` when set and
the platform roots otherwise. `socks*` proxies and `proxy = "env"` are refused
for WebSocket sessions (`docs/DEBT.md`).

A `[graphql]` session offers its protocol first in `Sec-WebSocket-Protocol`
(`graphql-transport-ws` or `graphql-ws`), then the request's `subprotocols`.
After the handshake it sends compact JSON text frames, with the keys in this
order:

1. `{"type":"connection_init"}`, with `"payload"` when `init_payload` is set.
2. After the server's `connection_ack`: `{"id":"1","type":"subscribe","payload":
   {"query":…,"variables":…,"operationName":…}}` (legacy: `"type":"start"`).
   `variables` and `operationName` are left out when they are empty. The
   server must answer `connection_init` within the handshake timeout.
3. `{"type":"pong"}` for each server `ping`; a legacy `ka` gets no answer.
4. The client closes with 1000 after the server's `complete` for id `1`, or
   after an `error` (the session then fails with the error payload). Cancel and
   `Ctrl+W d` send `{"id":"1","type":"complete"}` (legacy: `"type":"stop"`)
   before the close. Without a controller (`sendito run`) the session waits
   for `complete` or the deadline.

## MCP request

An MCP request calls one tool, reads one resource or gets one prompt on a
server configured in `[mcp.servers]`:

```toml
kind = "mcp"
server = "remote"
tool = "search"
arguments = '''
{"query":"{{query}}"}
'''

[options]
timeout_ms = 5000

[[scripts.assert]]
from = "jsonpath"
expr = "$.structuredContent.ok"
op = "eq"
value = "true"
```

`op` chooses what the request does: `tool` (the default, left out of the file)
calls `tool`; `resource` reads the resource `uri`; `prompt` gets the prompt
`prompt` with `arguments`. Only the field of the op is written:

```toml
kind = "mcp"
server = "docs"
op = "resource"
uri = "file:///{{name}}"
```

```toml
kind = "mcp"
server = "docs"
op = "prompt"
prompt = "summarize"
arguments = '''
{"topic":"{{topic}}"}
'''
```

`arguments` is JSON text and must be an object or empty. When omitted it defaults
to `{}`; an explicitly empty string omits the `arguments` property on the wire.
The text is stored and read as written (a half-typed object is a valid file) and
is rejected only when the call is sent. Server, tool and arguments are rendered
with the active scope. `server` is either a name from `[mcp.servers]` or a
`http(s)://` URL, which connects directly (Streamable HTTP, no configured
auth; variables may hold the whole URL). Authentication is configured on the
server, not on the request. The timeout covers the entire session; it defaults
to `[mcp] timeout_ms`
(30000 ms). Scripts see the full result as JSON (the tool result, the
`resources/read` result with its `contents`, or the `prompts/get` result with
its `messages`); status is 0 for success or 1 for a tool's `isError: true`.

### What goes on the wire

A single request and each list open a separate session. A folder run of
`sendito run` keeps one session per server for the run, and the interface
keeps one per server and environment until it is idle for `[mcp]
idle_timeout_s` seconds (default 300; 0 opens a session per call), the
environment changes, `:mcp restart` runs or the app quits. A kept session
skips `initialize` and continues the IDs; when it fails on the transport, a
new session sends the call once more. Sendito sends compact JSON-RPC 2.0:
`initialize` (ID 1, proposed protocol version `2025-06-18`, empty capabilities
and client name/version), `notifications/initialized` (no ID), then
`tools/list`, `tools/call`, `resources/read` (`{"uri": …}`) or `prompts/get`
(`{"name": …, "arguments": …}`, without `arguments` when the text is empty)
(ID 2). The interface's list asks `resources/list`,
`resources/templates/list` and `prompts/list` too, only when the server
declares `resources` or `prompts` in its capabilities. List pagination sends
additional requests with increasing IDs and the returned cursor. Tool and
prompt arguments are parsed and serialized as JSON, not sent byte-for-byte as
written. The client recognizes `2024-11-05`,
`2025-03-26`, `2025-06-18` and `2025-11-25`; other versions produce a warning.

* **stdio:** one UTF-8 JSON object and newline per message on the child process's
  stdin/stdout. The child inherits the process environment with configured `env`
  entries added; stderr is reported in the log.
* **Streamable HTTP:** a POST per message with `Content-Type: application/json`
  and `Accept: application/json, text/event-stream`, plus configured headers and
  HTTP framing headers. After initialization, a returned `Mcp-Session-Id` and
  the negotiated `Mcp-Protocol-Version` are sent on subsequent POSTs. JSON and
  SSE response bodies are accepted. Bearer or OAuth authentication adds an
  `Authorization` header. OAuth retries once after a 401 and token refresh.
  MCP and OAuth HTTP requests do not follow redirects and advertise `h2` and
  `http/1.1` via ALPN, as the HTTP client does. OAuth endpoints and the protected
  resource URL require HTTPS except for loopback HTTP. Authorization, token
  exchange and refresh send the MCP server URL as the `resource` parameter.

The client calls tools, reads resources and gets prompts; it does not consume
a server-initiated GET stream or the legacy HTTP+SSE transport. See `docs/DEBT.md` for current limits.

## Folder settings

A folder (and the collection root) can hold a `folder.toml`. Its headers, auth,
variables and scripts apply to every request below that folder, in its
subfolders too. The file is optional; the tree does not show it as a request.

```toml
description = "Every call of the user API."   # optional; see Description

[[headers]]                     # added to the requests below (gRPC: metadata)
name = "X-Tenant"
value = "{{tenant}}"

[auth]                          # the auth of the requests that inherit it
type = "bearer"                 # the same types as a request, plus "inherit"
token = "{{token}}"

[[vars]]                        # variables (see the lookup order above)
name = "tenant"
value = "acme"
enabled = true                  # default true

[[scripts.pre]]                 # the same tables as a request's scripts
var = "ts"
value = "{{$timestamp}}"
```

How a request inherits:

* **Auth**: a request without `[auth]` (or with `type = "inherit"`) uses the
  auth of the nearest folder that sets one; with none, no auth is sent.
  `type = "none"` in the request turns inheritance off. A folder with
  `type = "inherit"`, or without `[auth]`, passes on the auth from above it.
  MCP requests have no auth here (it belongs to the server in the config).
* **Headers**: the folders' headers come first (the collection root first),
  then the request's. A header that a closer folder or the request also
  defines (the name compared without case) replaces the ones from further up;
  when that closer row is disabled, the header is not sent at all. For gRPC the
  folders' headers are sent as metadata, with lower-case names. MCP requests do
  not get headers.
* **Variables**: one layer per folder, above the environment and below the
  runtime variables.
* **Scripts**: the folders' pre-request, extract and assert rows and their
  Lua scripts run before the request's own, the collection root first.

An unsaved request inherits from the collection root only. A `folder.toml`
that cannot be read stops the send of every request below it, with the file
named in the error: sending without the auth it defines would be wrong. A file
that is a request (it has `kind`) is refused the same way; rename it.

The exports (`sendito curl`, `sendito http`, `:curl`, `:httpfile`) and the
history show the request as it is sent, with what it inherits.

## Saved examples

A request's example responses live in `<request name>.examples/` next to its
file, one TOML file per example. Renaming, moving, duplicating or deleting the
request does the same to the directory. Examples are for HTTP requests.

```toml
# Users/list users.examples/200-ok.toml
status = 200
reason = "OK"                   # optional
body = '''
{"users": []}
'''
# body_file = "200-ok.bin"      # instead of body, for a body that is not UTF-8

[[headers]]
name = "Content-Type"
value = "application/json"
```

`:saveexample [name]` saves the response on screen (the name defaults to the
status and reason: `200-ok`; a taken name gets ` (2)`). The body is saved as
received, before a jq filter, with the secrets the server echoed masked as
on screen; the values of `Set-Cookie`, `Cookie`, `Authorization` and headers
whose name has `token`, `secret`, `key` or `session` are saved as `••••••`.
`:examples` lists them and shows one in the response pane, and
`:examples delete <name>` deletes one. Examples are never sent.

## Snippets

Save one UTF-8 snippet per `<name>.<language>` file. Sendito reads `snippets/`
next to the global config and `.sendito/snippets/` in the project. The project
copy wins if the name and language match. The extension labels the snippet;
it does not limit where you can insert it.

Use `$1` or `${1}` for an empty field and `${1:default}` for a field with text.
The editor visits positive field numbers in order. Use `$0` for the final
cursor position. Other dollar signs stay in the text.

## Environment files

`.sendito/environments/<name>.toml` and `.sendito/collection.toml`:

```toml
production = true                                     # optional: confirmation for HTTP mutations and audit log
dotenv = ".env.dev"                                   # optional: the .env file of dotenv variables
theme = "crimson"                                     # optional: the color theme while this environment is active

[variables]
base_url = "http://localhost:8080"                    # plain: stored in this file
token = { source = "local" }                          # .sendito/secrets.toml
api_key = { source = "keychain" }                     # OS keychain
signing_key = { source = "file", path = "~/.acme/key" } # contents of a file
admin_pw = { source = "local", key = "admin" }        # explicit key in secrets.toml
deploy = { source = "keychain", key = "acme/deploy" } # explicit keychain account
db_url = { source = "dotenv", key = "DATABASE_URL" }  # a key of the .env file
```

Each variable has exactly one source; sources can be mixed in one environment.

| Source | Where the value lives | Notes |
|---|---|---|
| plain string | the env file itself | versioned with the collection; not a secret |
| `local` | `.sendito/secrets.toml`, section `[<env>]` (`[_collection]` for collection variables), key = `key` or the variable name | gitignored by `sendito init` |
| `keychain` | OS keychain, service `sendito`, account = `key` or `<collection name>/<env>/<variable>` | Linux: Secret Service (GNOME Keyring, KWallet); macOS: Keychain |
| `file` | the file's contents, one trailing newline removed | path relative to the collection root, `~/` expanded |
| `dotenv` | the environment's `.env` file, key = `key` or the variable name | read only: Sendito never writes the file |

The top-level `production = true` marks an environment as production. HTTP
requests with `POST`, `PUT`, `PATCH` or `DELETE` ask for confirmation in the UI
and need `--allow-production` in `sendito run`, `sendito watch` and
`sendito serve`. Every send on that environment is appended to
`.sendito/audit.jsonl` (owner-only, at most 4 MiB, oldest lines dropped) with
the timestamp, environment, source, name, path, badge, masked target, status,
duration, size and error. The log never holds bodies, headers or secret values.
A method that still contains a `{{placeholder}}` counts as mutating.
An environment file that cannot be read counts as production. A pre-request
script that changes the method to a mutating one is refused unless the send
was confirmed or has `--allow-production`.
`collection.toml` cannot have `production`.

The top-level `dotenv` key sets the path of the `.env` file for the `dotenv`
variables of that file (the ".env file" line of the environment editor).
Without it, the path is `.env` at the collection root.
A relative path starts at the collection root, and `~/` is expanded.
`collection.toml` takes the same key for the collection variables.

The top-level `theme` key names the color theme (a built-in theme or one of
yours) that the app shows while the environment is active; without it, the
app shows `[ui] theme`. A name that no theme has falls back to `[ui] theme`
with a warning. `collection.toml` cannot have a `theme`. The key changes only
the screen, never the request. The file
uses the usual `.env` syntax: `KEY=value` lines, `#` comments, an optional
`export`, single or double quotes, and `${VAR}` substitution (from the earlier
lines, then from the process environment). Sendito does not load the file into
the process environment. A parse error names the file and the line, never the
line's text.

Values from `local`, `keychain`, `file`, `dotenv` and `{{$processEnv.NAME}}` are secrets, and so is any value built
from one (for example a header `Bearer {{token}}` or a pre-request variable that
references a secret). Secrets are masked (`••••••`) in the UI, kept as
`{{placeholders}}` in `history.jsonl` and in exported curl commands (unless you
ask for `:curl!`), and scrubbed from error messages. A secret a server echoes is
masked as it was sent and when it comes back JSON-escaped or percent-encoded;
secrets shorter than 3 characters are not masked in echoes.

Environment names cannot start with `_`, and `runtime` is reserved for the
values scripts set. The environment editor (`Ctrl+W V`) can
set secret values; they are written to their source (secrets file or keychain),
never to the env file.

### `.sendito/secrets.toml`

```toml
# Local secret values. Keep this file out of version control.

[local]
token = "eyJhbGciOi..."

[_collection]
shared = "..."
```

The file is written with owner-only permissions (0600 on Unix), as is a `file`
secret that Sendito writes; a secrets file other users can read is tightened when
it is read.

## Project and global config

Precedence: built-in defaults < global `$XDG_CONFIG_HOME/sendito/config.toml`
(default `~/.config/sendito/config.toml`, also on macOS) < project
`<collection>/.sendito/config.toml`. A file that cannot be read is skipped with a
warning in the status line.

```toml
[collection]
name = "acme"            # used in keychain account names; default: directory name
ignore = ["target", "node_modules", "vendor", "dist", "build"]

[ui]
vim_mode = false
theme = "auto"           # a built-in theme (auto, dusk, daylight, dracula, nord...;
                         # `sendito theme list`) or a theme file of yours (docs/THEMES.md)
icons = "unicode"        # unicode | nerd (Nerd Font icons)
sidebar = "left"         # left | right
sticky_folders = true    # pin the folders of the top tree row while scrolling
mouse = true
confirm_quit = true
confirm_destination = true  # the first send to a destination that is not in
                         # the trust list ([trust]) asks first
reopen_tabs = true       # restore the open tabs of the last session at start
watch_interval_s = 5     # :watch re-sends the active request this often
bell_after_s = 10        # the bell rings when a request runs this long; 0 = off
stream_messages_kept = 10000  # messages a gRPC/WebSocket stream keeps; oldest go first
hints = "full"           # footer key hints: full | short | off
hide_plain_secrets = false  # show •••••• for a credential typed as plain text
                         # in a request field (Ctrl+W * shows it)

[http]
timeout_ms = 30000
max_body_mb = 100        # larger bodies are truncated (a warning is shown)
cookie_jar = false       # default for requests that do not specify [options] cookies
proxy = "http://proxy.corp:8080"  # optional: also https:// and socks4:// socks4a://
                         # socks5:// socks5h:// (credentials may be in the URL).
                         # "env" reads HTTPS_PROXY / HTTP_PROXY / ALL_PROXY /
                         # NO_PROXY at send time (curl's precedence). Unset
                         # keeps the client's default discovery: the same
                         # variables, including NO_PROXY (the OS proxy settings
                         # are not read). Used by HTTP requests and MCP over
                         # Streamable HTTP; gRPC does not use it

[http.tls]               # optional: PEM material used by HTTP requests, gRPC
ca = "certs/ca.pem"      # and MCP Streamable HTTP servers (paths relative to the
client_cert = "certs/c.pem"  # collection root; ~/ expands). ca replaces the
client_key = "certs/c.key"   # platform roots; the client pair does mutual TLS
                         # and must be set together. A request's verify_tls = false
                         # skips server verification, so ca is unused there

[oauth.example]          # HTTP OAuth identity
grant = "authorization_code"   # default; or client_credentials | password | device_code
authorize_url = "https://example.com/authorize"  # authorization_code only
token_url = "https://example.com/token"
client_id = "client"
client_secret = "{{client_secret}}"  # optional, from a secret environment source
scopes = ["read"]
# device_authorization_url = "https://example.com/device"  # device_code only
# username = "{{api_user}}"       # password only
# password = "{{api_password}}"   # password only; keep it in a secret

[grpc]
deadline_ms = 0          # default deadline when a request sets none; 0 = none

[websocket]
timeout_ms = 10000       # default handshake timeout when a request sets none
                         # (0 = no limit: wait for the server)

[sse]
timeout_ms = 30000       # opening only; the event stream has no total timeout

[mqtt]
timeout_ms = 30000       # wait for CONNACK when a request sets none (0 = no limit)

[mcp]
timeout_ms = 30000
idle_timeout_s = 300     # the interface closes a kept server session after
                         # this many idle seconds (0 = a session per call)

[mcp.servers.local]
command = "my-mcp-server"
args = ["--stdio"]
env = { ROOT = "{{root}}" }

[mcp.servers.remote]
url = "https://example.com/mcp"
verify_tls = true
headers = { X-Client = "sendito" }

[mcp.servers.remote.auth]
type = "bearer"          # or "oauth"
token = "{{token}}"

[history]
enabled = true
max_entries = 10000
max_body_kb = 1024       # HTTP response body kept per entry; 0 keeps no response

[trust]                  # destinations the first send does not ask about:
hosts = []               # scheme://host:port, or stdio:command args for MCP

[keymap.all]             # see KEYMAP.md
send = ["f9", "ctrl+w e"]
```

For HTTP OAuth use `[auth] type = "oauth"` and `name = "example"` in an HTTP
request. How the token is obtained depends on `grant`:

* `authorization_code` (the default): a browser sign-in with PKCE. Sign in with
  `sendito auth login example --env local` or `:auth login example` in the UI;
  logout with the corresponding `logout` command. The authorization URL is
  available even when no browser opens.
* `device_code` (RFC 8628): `auth login` asks `device_authorization_url` for a
  code, shows the page and the code to enter there (and opens the page), then
  polls `token_url` at the interval the server gives (`slow_down` adds 5 s)
  until the user accepts, refuses or the code expires.
* `client_credentials` and `password`: no sign-in. When a request needs a token
  and the stored one is missing or expired, Sendito asks `token_url` for a new
  one (`grant_type`, the `username` and `password` for `password`, `scope`,
  `client_id`, `client_secret`). A refresh token is used when the server sends
  one; when the refresh fails, a new token is requested. A keychain that
  cannot be read (a CI host) counts as "no token". `auth login` gets a token
  at once, which checks the credentials.

Tokens are kept in an OS keychain account isolated by collection, environment
and identity. The endpoint and client fields can use environment variables;
secrets are allowed only in `client_secret`, `username` and `password`, never in
URLs, client ID or scopes. OAuth endpoints and protected
HTTP URLs require HTTPS except for loopback. An explicit Authorization header wins.
On HTTP 401 Sendito refreshes the token and retries the request once; this may
repeat a request with side effects. Exports use a `{{oauth.example}}` placeholder
rather than reading a token from the keychain. HTTP OAuth is not available for gRPC.

For MCP OAuth, replace the bearer auth table with `type = "oauth"`. Optional fields
are `client_id`, `client_secret`, `authorize_url`, `token_url`,
`registration_url` and `scopes` (an array). Sign in with `:auth login <server>`
in the app or `sendito mcp login <server> [--env <name>]` from the collection;
`:auth logout <server>` or `sendito mcp logout <server>` deletes its tokens.
When a server asks for a sign-in (a `401` with a Bearer challenge) and has no
auth table, the app offers the sign-in and then writes `type = "oauth"` for
that server. Tokens are stored in the OS keychain under `<collection>/mcp/<server>`.
Do not put client secrets directly in versioned config. Server command, arguments,
environment values, URL, headers and bearer token are rendered when calling a
tool. A `headers` entry named `Authorization` wins over the bearer or OAuth
token, as in HTTP requests. The URL and the OAuth settings may use
`{{variables}}`; only `client_secret` may use a secret.

Stored OAuth tokens (HTTP and MCP) record the server they were issued for: the
MCP server URL after `{{variables}}` render, or the HTTP token endpoint. When the config names
another server, the tokens are not sent and the request asks to sign in again.

Settings changed in the UI write only the key they change, and the MCP server
editor only the `[mcp.servers]` table: the rest of the config file, comments
included, stays as it was.

`NO_COLOR` (any non-empty value) disables colors regardless of the theme.
`auto` picks `daylight` when `COLORFGBG` reports a light background, else `dusk`.
Terminals without 24-bit color get the nearest 256-color palette.

Theme files are `*.toml` in `themes/` next to the global config file and in
`<collection>/.sendito/themes/` (the collection's wins for the same name). Their
format and every color token are in [docs/THEMES.md](docs/THEMES.md).

## Local state files

These files are written owner-only (`0600` on Unix): a draft or a stored request
can hold a token typed into it.

* `session.toml` — open tabs (path, or the unsaved request as a draft in request
  format; `pinned = true` for a pinned tab), active tab, layout, expanded
  folders, favorite requests (`favorites`, relative paths in the order they
  were added), active environment, non-secret runtime variables and the
  config scope of the settings (`config_scope`: `global`, the default, or
  `project`). Restored on start. Favorites and the scope belong to one user:
  the file is gitignored.
* `profiles.jsonl` — one JSON object per normal send whose response has a
  status: `{"ts","fp","env","status","duration_ms","size"}`. `fp` is a hash of
  the request kind, environment, method and target template (no variable
  values or body). At most 2 MiB; the oldest complete lines are dropped. Watch
  repeats are not recorded. The TUI compares the new time with the last run
  and shows the median and a sparkline in Timing.
* `audit.jsonl` — the production audit log described under
  [Environment files](#environment-files).
* `history.jsonl` — one JSON object per sent request:

  ```json
  {"ts":"2026-11-21T10:15:30Z","name":"list users","path":"Users/list users.toml",
   "env":"local","badge":"GET","target":"http://localhost:8080/users",
   "template":"{{base_url}}/users",
   "request":"kind = \"http\"\n...","status":200,"duration_ms":14,"size":291,
   "response":"1764150000123-4242-1"}
  ```

  `target` is the URL (gRPC: target/service/method) as it was sent, with secret
  values masked; `template` is the same as written. `request` is the request as
  written, in this file format, with its `{{variables}}` unsubstituted:
  opening or resending an entry resolves it again with the active environment,
  and saving it to the tree keeps the variables. Secret values are never
  written. The file is trimmed to `max_entries` (newest kept).
* `history/<response>.toml` — the response of an HTTP history entry, named by
  the entry's `response` key, in the format of a [saved example](#saved-examples)
  (a body that is not UTF-8 goes to `<response>.bin`). The secrets of the
  request that the server sends back are masked, as are the credential
  headers (`Set-Cookie`, `Authorization`, …). The body is cut at
  `[history] max_body_kb` (`0` keeps no response); an entry whose `size` is
  larger than the body was cut. A trim of `history.jsonl` deletes the
  response files of the entries it drops, and clearing the history deletes
  the directory. Other request kinds keep no response.
