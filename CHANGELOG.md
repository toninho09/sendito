# Changelog

## 0.4.3 — 2026-12-27

### Security

* The OS keychain on Linux uses `zbus` 6, which corrects RUSTSEC-2026-0724: a
  message with an unknown header field could cut Sendito off from the keychain.
  Secrets that older versions saved stay readable.

### Fixes

* When the OS keychain does not open, the error gives the cause.

### Dependencies

* All the libraries are at their latest compatible versions. The `keyring`
  crate is replaced by `keyring-core` and the store of each system.

### Documentation

* The site opens on a landing page with recorded screens of Sendito that the
  visitor can control, in the 32 RGB themes. The README moves to
  `introduction.html`; the other pages keep their addresses. `make site-frames`
  records the screens.
* The "edit" links of the site open the right file on GitHub.
* The README installs the current release and counts the themes correctly.

## 0.4.2 — 2026-12-19

### Fixes

* MQTT: a cancel always closes the connection without DISCONNECT, so the
  broker publishes the Last Will. On a multi-thread runtime the session could
  send a DISCONNECT in the window of a cancel; `mqtt_cancel_sends_the_last_will`
  caught it in the Release workflow of 0.4.1.

## 0.4.1 — 2026-12-19

### Quality-of-life

* Apifox exports import: an OpenAPI document with the `x-apifox-folder` or
  `x-apifox-project` extension is recognized as Apifox, the folder chain of
  each operation comes from `x-apifox-folder` (an operation without it stays
  at the root and its tags are ignored), and the `api.environments.json`
  file next to the spec becomes selectable environments. A document without
  the extensions imports as plain OpenAPI as before.
* Hoppscotch collections import: an exported collection document (one
  collection, a list, or the `v`-numbered export) becomes requests, nested
  folders, descriptions, saved examples and basic/bearer/API-key auth, and
  an exported environment file becomes a selectable environment.
  `<<var>>` templates become `{{var}}` templates. GraphQL requests, requests
  without an endpoint, binary bodies, file parts and other auth kinds are
  listed under "not imported" with the reason.
* Thunder Client collections import: a `thunder-tests/` directory, a
  `thunderCollection.json` file or an exported document becomes requests,
  folders, descriptions and basic/bearer/API-key auth; the sibling
  `thunderEnvironment.json` becomes selectable environments with the default
  one first. Scriptless tests and pre-request scripts are listed under
  "not imported" with the reason.
* Yaak workspaces import: a directory of synced `*.yaml` files or an exported
  JSON document becomes requests, nested folders in `sort_priority` order,
  descriptions and basic/bearer/API-key auth, with the JSON, raw, GraphQL,
  form and multipart bodies. The workspace environment fills the collection
  variables and the others become selectable environments. gRPC and WebSocket
  requests, binary bodies and other auth kinds are listed under "not
  imported" with the reason.
* A request with an `[origin]` table validates every response against its
  OpenAPI operation: the body is checked against the schema of the status
  code and media type the spec describes, and the result is a `schema`
  assertion in the Results tab. The spec is read again on every send, and a
  failed check fails `sendito run` (exit 1) and appears in the reports.
* An OpenAPI/Swagger import writes an `[origin]` table (spec file, method,
  path, `operationId`) into each HTTP request. Importing the same file again
  updates the requests it still has — the generated URL, params, headers and
  body follow the spec while the rest of the file keeps the user's edits —
  and the report lists the requests the spec dropped under "Needs action".
* The command palette remembers the commands it ran in a session: `Ctrl+Up` brings the previous entry
  back, `Ctrl+Down` walks forward and restores the draft. The history keeps the last 100 entries in
  memory only.
* A rejected jq filter underlines the rejected piece of the expression in the query bar (jaq reports the
  position on the printed caret line), so the mistake is visible without reading the error text.
* Durations read as people read them: a 90 second response shows `1m 30.0 s` instead of `90000 ms` on the
  request tab, the Timing tab and the footer. Below one second the text stays (`5.0 ms`, `900 ms`). The
  live counter on the Send button keeps its three decimals, and the CLI output is unchanged.
* The first send to a destination that is not in the trust list (`[trust]` of the global config) opens a
  "Confirm destination" dialog with the resolved host, port and TLS (or the MCP server command);
  `Cancel` is preselected, `Send` saves the destination and sends. Watch repeats and run tabs share the
  ask; in a run tab `Cancel` drops that request from the run. Turn it off with `ui.confirm_destination`.
* `C` in the value window (`v`) opens the "Copy as" picker: copy the value as a jq path, a JSON
  Pointer (RFC 6901), a JSON string literal or Base64. `Esc` goes back to the window.
* `F2` on a TLS path row of Settings (CA certificates, Client certificate,
  Client key) opens the folder picker; the picked path saves like a typed
  value.
* A click on a Lua script error line in the response opens the Scripts tab on
  the Lua editor at that line; a script inherited from a folder says where it
  comes from. Script errors now name the phase: `request pre script:3: boom`.
* Compare responses with `Ctrl+W D` or `:diff [previous|example|history]`; the
  new **Diff** response tab shows status, time, size, header changes and a
  unified body diff.
* `:watchset` opens watch options (interval presets, stop on error, status or
  body change, assertion and jq stop conditions). `sendito watch <request>`
  repeats an HTTP request in the CLI with `--when`, `--when-jq`, `--exec` and
  `--exit-on-match`.
* The command palette searches the collection: request fields, folder settings,
  environments (non-secret plain values), examples, snippets, descriptions and
  history responses (masked and bounded), with `@body`, `@header`, `@script`,
  `@env`, `@folder`, `@desc`, `@example`, `@history` and `@snippet` prefixes.
* TLS uses the `aws-lc-rs` crypto backend in rustls (replacing `ring`), for
  HTTP, gRPC, WebSocket and MQTT connections.
* Local diagnostics after a typing pause (JSON, GraphQL, Lua, JSONPath, XPath,
  regex, jq bar and placeholders) with a Problems list and jump; `Ctrl+W /` or
  `:comment` comments/uncomments selected lines in GraphQL and Lua.
* Execution profiles per request fingerprint show the median and a sparkline in
  Timing and note runs that are slower or faster than the last one.
* Environments can set `production = true`: HTTP mutations ask for confirmation
  in the TUI and need `--allow-production` in `run`/`watch`/`serve`; every send
  is written to `.sendito/audit.jsonl`.
* Multi-selection in the tree (`Space` marks, `c` clears): bulk delete, move,
  duplicate, favorite, run and copy as curl.
* Request tabs show the last status code (or ok/error glyph) and duration.
* `sendito list`, `sendito show` and `sendito help`; `sendito run` adds
  `--only-failed <report.json>` and `--changed [REF]`.
* `:savesnippet [name]` saves the selected text as a project or global snippet.

### Terminal UI

* Select text in the response tabs and in the value window: drag with the
  mouse or use `Shift+↑/↓/←/→`; `y` copies the selection (the whole text
  when nothing is selected), `Esc` clears it and the footer counts it.
* Insert saved snippets with `@snippet`. Use `Tab` to move between fields.
* Copy and edit a theme with `:theme new`. Preview colors before saving.

* A right click opens a menu at the pointer with the commands of the pane or
  the dialog under it, each with its key: the commands of the pane first, then
  the global ones by `Ctrl+W` group, under the title of the group. The menu
  lists only the commands that apply where it opens, skips the titles with
  `↑` `↓`, and scrolls when it is longer than its box. The right click focuses
  and selects as a click does, without acting. `Enter` runs, `Esc` or a click
  outside closes; outside a pane, the right click opens the palette.
* The key hints and the `Ctrl+W` box list only the commands that apply now,
  as that menu does: no `save` for a clean request, no `cancel` when nothing
  runs, so the next hint moves up.
* In the menu of the tree, `n new request here` creates the file in the
  selected folder; the global `new HTTP`, `new gRPC`, ... open an unsaved tab.
* `Ctrl+W Space` opens the menu of the focused pane at the top left of the
  pane, the same menu as the right click.
* The command palette lists the help first, then cancel while a request runs,
  then the commands of the focused pane and the rest by `Ctrl+W` group. The
  actions that do nothing now come last, dim; `Enter` on one of them closes
  the palette and says why.
* The palette lists a `Help: <page>` row for each page of the help. A word of
  the page text finds the row; `Enter` opens the page.
* A confirm question starts with the focus on its neutral button (Cancel, Keep
  editing), not on the action it asks about.
* The `ui.reopen_tabs` setting (default on) restores the open tabs and
  drafts of the last session at start; off, the layout stays and the tabs do
  not reopen.
* History rows show the age of the request (`just now`, `3 min`, `2 h`),
  and `HH:MM:SS` from 24 h on.
* The Cancel button shows the elapsed time with milliseconds (`12.345 s`,
  `1m 05.123 s`).
* The top bar ends with the key caps `Ctrl+P menu` and `Ctrl+Q quit`; a click
  on each runs it. On a narrow bar the `quit` key drops out first, then `menu`.
* Shift with the wheel, or the horizontal wheel, scrolls the response sideways
  while it does not wrap.
* The scrollbars of the sidebar tree and of the response take the mouse: drag
  the thumb to scroll, click the track to page towards the click.
* `Alt+Left` and `Alt+Right` go back and forward between the tabs you visited.
* `Ctrl+Q` with unsaved tabs opens a "Close tabs?" dialog: one row per tab,
  with `save` or `discard` for each. A tab without a file asks for its name
  first. The dialog notes the tabs that still run.
* The terminal bell rings when a request runs for `[ui] bell_after_s`
  seconds (default 10, also in Settings), once per request; `0` turns it off.
* Sendito looks at the disk every 2 seconds. A request file written by
  another program reloads in a clean tab; a dirty tab keeps its edits and
  the status line says that its file changed (`:revert` loads the file
  again, `Ctrl+S` overwrites it). A file that does not parse says why. When
  several files change at once, one message lists them all. A config file
  or a theme written outside applies without a restart.
* `Ctrl+F` (or `/` in vim normal mode) finds and replaces in a multi-line
  editor: a bar under the editor with the match count, `Enter` / `Shift+Enter`
  for the next and previous match, `Alt+C` for the case, `Ctrl+R` for the
  replacement field, `Alt+R` / `Alt+A` to replace this or every match.
* `contrast-light` is a built-in theme with a white background and dark accents.
* Press `v` to inspect the response value at the cursor in a separate window.
* Search history with `/` in the History sidebar or `@history` in the command palette.
* HTTP Watch marks changes between successive JSON responses.

## 0.4.0 — 2026-11-27

### MCP server for agents

* `sendito serve [PATH]` serves a collection to an AI agent as an MCP server
  on stdin and stdout: `claude mcp add sendito -- sendito serve <collection>`.
* Tools: `list_requests`, `read_request`, `list_environments`,
  `preview_request` (an HTTP request as a curl command, not sent),
  `import_curl` (a curl command as request TOML), `run_request`,
  `run_folder`, `send_request` (a request written as TOML), `write_request`,
  `create_folder`, `move` and `delete`. `--read-only` offers only the tools
  that do not change files; `--no-send` offers no tool that sends.
* Each tool has a `title` and an `outputSchema`. `list_requests` shows the
  descriptions and takes a `depth`. `run_folder` sends
  `notifications/progress` when the call gives a `progressToken`, and with
  `failures` returns the response of each request that does not pass.
* A tool sees the collection as the tree does: a `.toml` file that is not a
  request and a directory without requests cannot be read, changed or
  deleted. `move` changes nothing when the new path is taken.
* A sent request reads only the files of the collection: a body file, a
  multipart file, a JWT key or a `.proto` file outside it (or under a hidden
  directory) makes the send an error.
* A call with the id of a call in flight gets an error.
* The tree scan reads the description of each request with its badge, so
  `list_requests` does not open each file again. The scan also reads a
  `method` written after a description that has a line starting with `[`:
  before, the badge showed `GET`.
* `--allow-env <names>` limits the environments the agent can see and send
  with; a call that names another environment gets an error.
* A send returns the outcome, the assertions and the response of every kind:
  the HTTP status, headers and body, or the gRPC, WebSocket, SSE, MQTT and MCP
  messages, cut at `max_bytes` (64 KB by default).
* The agent sees variable names, not secret values; a secret the server
  echoes back is masked, and hidden files (`.sendito/`, `.env`) are out of
  reach. The masking prevents accidents, not an agent that wants a secret:
  the documentation says so and points to `--allow-env` and `--no-send`.
* The resource `sendito://format` gives the agent `FORMAT.md`.
* `notifications/cancelled` stops a send in flight.
* A config change is read before the next tool call.
* The final URL of an HTTP response is masked like the headers when a secret
  is echoed in it (also in the interface).
* The MCP client and server recognize protocol version `2025-11-25`.
* `make test T=<file>` runs one integration test file.
* A guide ("Let an AI agent use your collection") shows the setup for Claude
  Code, Claude Desktop and Cursor; the troubleshooting page covers a server
  that does not start and a secret that does not load.

### Template functions

* A placeholder can call a function: `{{ $uuidBytes(user_id) }}` sends the 16
  bytes of a UUID as base64, the JSON form of a protobuf `bytes` field. An
  argument is a `'literal'`, a variable or another call
  (`{{ $hexBytes($sha256(body)) }}`).
* Functions:
  * IDs and bytes: `$uuidBytes`, `$uuidFromBytes`, `$uuidV5`, `$uuidV7()`,
    `$ulid()`, `$hexBytes`, `$bytesHex`.
  * Encoding: `$base64`, `$base64Url`, `$base64Decode`, `$hex`, `$urlEncode`.
  * Hashes and HMAC: `$md5`, `$sha1`, `$sha256`, `$sha512`, `$hmacSha256`,
    `$hmacSha256Base64`.
  * Time: `$timeAdd`, `$isoFromUnix`, `$unixFromIso`.
  * Text and JSON: `$upper`, `$lower`, `$trim`, `$len`, `$jsonEscape`,
    `$jsonString`, `$replace`, `$substr`, `$padLeft`, `$default`.
  * Random: `$randomInt`, `$randomHex`, `$randomString`. A random call keeps
    one value for the whole send, as `{{$uuid}}` does.
* A bad value, an unknown function or a wrong number of arguments leaves the
  placeholder unresolved; the value is a secret when an argument is a secret.
* New wire corpus case `grpc/17-template-functions`.

### Lua function catalog

* The `*.lua` files in `.sendito/lua/` of the collection and in
  `~/.config/sendito/lua/` define your Lua functions once. The collection's
  file wins over a global one with the same name.
* Every `pre` and `post` script can call them, also in folder scripts.
* A template calls them as `{{ $lua.order_id('order', 42) }}`. The function
  reads variables (`vars.get`, `vars.has`, `render`) but cannot set them. The
  value is a secret when an argument or a value it read is a secret, and it
  stays the same for the whole send.
* A catalog file with an error, or one that changes a Sendito name such as
  `hash`, is left out with a warning.
* The corpus case `grpc/17-template-functions` calls a catalog function.
* The calls of one send share one Lua state: the catalog loads once per send.
* The editor reads the catalog again within 2 seconds after a file changes;
  the status line says so, or names the file that failed.

### Values asked at send time

* `{{ $prompt('Label') }}`, `{{ $prompt('Label', 'secret') }}` and
  `{{ $select('Label', 'a', 'b') }}` get their value when the request is
  sent. Every call with the same label gets one value per send.
* The TUI asks one question per label, one dialog after the other. It
  suggests the last value of a label that is not a secret, kept in
  `.sendito/session.toml`. A watch asks once.
* `sendito run --prompt 'Label=value'` answers. Without the flag a terminal
  asks; with no terminal the request is not sent (exit code 3) and the
  message names the flag. A folder run asks each label once.

### Values from another response

* `{{ $response('Auth/login', '$.token') }}` gives a JSONPath of the body of
  the last response of another saved HTTP request, in the same environment:
  from this session, then from the history.
* A third argument says when that request is sent first: `if_missing`
  (default), `if_older:<seconds>`, `always` or `never`. The TUI and
  `sendito run` send it with its own folders and scripts; the variables its
  scripts set go to the runtime variables.
* The value is a secret. A cycle, a request that is not HTTP, a failed
  dependency or a JSONPath with no match stops the send with the reason.
* The Results tab and `sendito run` (`log:`) say where each value came from.
* New wire corpus case `http/59-response-dependency`.
* `RunCtx` keeps the session's responses (`runner::ResponseCache`).

### Unresolved functions

* The confirmation before a send and the refusal of `sendito run` give the
  reason of a function call that fails, for example
  `{{ $uuidBytes('abc') }} ("abc" is not a UUID)`. A secret in the reason is
  masked.
* The editor and the first check of a send know the variable names, not the
  secret values: they count a call with a secret argument, such as
  `{{ $uuidBytes(user_id) }}`, and a Lua call as defined. After the values
  load, the UI runs the calls and asks before it sends one that fails
  ("Functions not resolved"), as `sendito run` refuses.
* Tests read the Lua catalog from the global config folder only when the
  project is opened with one, as for `config.toml`: the wire corpus does not
  see your `~/.config/sendito/lua/`.

### Run reports

* `sendito run <folder> --report junit|tap|html` prints a JUnit XML, TAP or
  HTML report to stdout, next to the existing `json`.
* `--report-file <format>=<path>` writes a report to a file and can repeat:
  `--report-file junit=results.xml --report-file html=report.html`.
* A report file that cannot be written makes the exit code 3.

### External editor and pager

* `Ctrl+W O` or `:edit` opens the focused multi-line text (body, GraphQL
  query, Lua script, message) in `$VISUAL`, `$EDITOR` or `vi`; the edited
  text replaces it when the editor exits. The temporary file is owner-only
  and is deleted after.
* `o` in the response or `:pager` shows the response tab, as on screen, in
  `$PAGER` or `less`.

### History keeps the response

* An HTTP history entry keeps its response in `.sendito/history/`: status,
  headers and the first `[history] max_body_kb` of the body (default 1024 KB;
  `0` keeps none; also in Settings). Echoed secrets and credential headers
  are masked, also for `sendito run`.
* Enter on a history entry shows that response, marked `history: <time>`;
  after the request is saved, `:saveexample` saves it as an example.
* A trim deletes the response files of the dropped entries; `:clearhistory`
  deletes them all. `sendito init` adds `.sendito/history/` to `.gitignore`.

### HAR import and export

* `sendito import file.har` (and `:import`) reads a HAR file, such as "Save
  all as HAR" from a browser: one folder per host, one request per entry, the
  URL as recorded, and the recorded response as a saved example.
* `sendito har <request|folder>` prints a HAR 1.2 document of the HTTP
  requests, without responses. Secret variables stay `{{placeholders}}`.

### Code export

* `:code <language>` and `sendito code <request> --lang <language>` give code
  that sends an HTTP request with Python `requests`, JavaScript `fetch`
  (Node.js 18+), Go `net/http`, HTTPie or wget. Secret variables stay
  `{{placeholders}}`; `:code!` and `--include-secrets` include them.
* curl, `.http` and code exports share one start (`prepare` in the import
  crate).

### Retry, repeat and delay

* `[options] retry` and `retry_interval_ms` (every request kind) make
  `sendito run` send a request again after an error or a failed assertion.
  The Options tab edits them.
* `sendito run --retry N` replaces the file's value for the whole run.
* `--repeat N` runs a folder N times with one variable scope; the reports
  name each round (`Users/list.toml#2`).
* `--delay <ms>` waits between two requests of a folder run.
* The JSON report gives `attempts` for each request.
* The echo test server has a `/flaky/<key>/<n>` route.

### Data files

* `sendito run --data <file>` runs a folder, or one request, once per row of a
  CSV file or a JSON array of objects. A row's values are variables above the
  folder variables and below the runtime values.
* Each row starts with a clean runtime and its own `$response` values, and
  does not read the history.
* The reports name each row (`Users/login.toml[2]`). `--data` with `--repeat`
  is refused (exit 3).
* The folder run engine moved to `crates/pipeline/src/suite.rs`, so the TUI
  uses the same one. Ctrl+C now stops a folder run and still writes the
  summary and the reports.

### Run tab

* `R` on a folder in the tree, or `:run [folder] [--data file]`, runs every
  request of the folder in a run tab, with the engine of `sendito run`.
* One row per request (mark, path, status, time, assertions); the response
  pane shows the selected row's response.
* The run uses the active environment and its own runtime values. The send
  key runs it again; the cancel key stops it. The session does not keep the
  tab.

### MCP resources, prompts and kept sessions

* An MCP request has an `op`: `tool` (the default), `resource` (reads `uri`)
  or `prompt` (gets `prompt` with `arguments`). The editor has an Operation
  field; the Target field holds the tool, the URI or the prompt name.
* F2 on the target (and `:mcptools`) lists the tools, resources, resource
  templates and prompts of the server.
* The interface keeps one session per server and environment, closed after
  `[mcp] idle_timeout_s` (default 300 s), on an environment change or with
  `:mcp restart`. A folder run of `sendito run` keeps one session per server
  for the run.
* New wire corpus cases `mcp/resource`, `mcp/prompt` and `mcp/session-reuse`.

### GraphQL subscriptions over WebSocket

* A WebSocket request with a `[graphql]` table runs one GraphQL operation over
  `graphql-transport-ws` (the default) or the legacy `graphql-ws`: query,
  variables, operation name and an optional `init_payload`. A file with
  `[graphql]` and `messages` is refused.
* The editor's Messages tab has a Send choice (Messages or GraphQL) and reuses
  the GraphQL body editors and completion; `:graphqlschema` asks the HTTP
  equivalent of the URL.
* Scripts read the last result's payload. A GraphQL `error` fails the session
  (`sendito run` exits 2).
* The WebSocket test server has a `/graphql` route; new wire corpus cases
  `ws/13-graphql-transport-ws` and `ws/14-graphql-legacy`.

### Shell completions and man page

* `sendito completions <shell>` prints a completion script for bash, zsh,
  fish, elvish or PowerShell.
* `sendito man` prints the manual page (roff).

### Footer key hints

* `[ui] hints` is `full` by default: the footer shows as many hints as fit,
  the most used first. `short` keeps the three most used.
* A warning or an error keeps the hints that fit beside it, not only
  `^W menu · F1`. The message gets at most half of the free room.
* A run tab shows its own keys: run again, `↑↓` choose row, `Enter` show
  response. Before, it showed save and edit, which do nothing there.
* A folder settings tab and the start screen no longer show send. The start
  screen shows new request.
* New hints: `Tab` next pane or field, stop watch on a watched tab, run folder
  and folder settings in the tree, and next match, fold all, copy path,
  jq here and pager in the response body.
* The hints show the keys of the keymap: a key changed in the keymap editor
  shows in the footer. In vim mode, copy shows `y y`.
* On the response tab bar, `←→` switch the tab and `Enter`/`↓` open it.
  Before, the viewer took these keys (scroll and fold).
* A note or a confirmation stays 10 s, or until the next key. A warning or an
  error stays until a new message replaces it. Before, a warning went after
  6 s and an error after 12 s.
* The dialog keys are keymap actions in a new "Dialogs" group:
  `dialog_confirm` (`Ctrl+S`, `F5`, `Ctrl+Enter`), `dialog_new` (`Ctrl+N`),
  `dialog_delete` (`Ctrl+D`), `dialog_prev_env` / `dialog_next_env`
  (`Ctrl+PageUp` / `Ctrl+PageDown`), `dialog_browse` (`F2`), `dialog_test`
  (`Ctrl+T`) and `dialog_sign_in` (`Ctrl+L`). They apply in the environment,
  MCP server, OAuth identity and import dialogs and in input dialogs. The
  buttons, help lines and hints show the keys you set. The keymap editor keeps
  fixed keys. `F5` and `Ctrl+Enter` now also save the environment and record
  editors, and `Ctrl+Enter` also confirms an input dialog.
* A key sequence (such as `Ctrl+W s`) for a dialog action gets a warning in
  the keymap editor and when the config loads: a dialog reads one key at a
  time.
* F2 on the MCP server field, the MCP target and the OAuth identity field is
  the `pick_value` keymap action, so it can be changed.

### Failure hints

* When a setting causes a failure, Sendito names the cause and the fix. The
  status line says a few words (`timeout too short`, `certificate not
  trusted`, `broker refuses the credentials`); the response pane, or the Log
  tab of gRPC, WebSocket, SSE and MQTT, has a `Fix:` line with the setting to
  change and its value (the timeout in ms, the environment to check).
* The causes: a timeout, a TLS failure (an untrusted certificate, a handshake,
  the `[http.tls]` files), a refused connection, a host name that does not
  resolve, a proxy, a closed connection, a missing file, an invalid URL or a
  variable the URL keeps, the OAuth setup, a gRPC status (`DEADLINE_EXCEEDED`,
  `UNIMPLEMENTED`, `UNAVAILABLE`, `UNAUTHENTICATED`), a WebSocket handshake
  refusal, an MQTT CONNACK code, and an MCP server command, URL or credential
  problem. A `407`, and a `401` or `403` after an OAuth token of `[oauth]`,
  get their fix as a note in Messages.
* `sendito run` prints a `hint:` line on stderr after the error; the reports
  list it under the problems; the JSON report has a `hint` string.
* A gRPC `NOT_FOUND` response suggests checking `service` and `method` when
  the message identifies an unknown service or method.
* The MQTT broker's CONNACK refusal keeps its code in the error text
  (`CONNACK refused: BadUserNamePassword`) instead of the generic "connection
  refused".

### jq bar

* A terminal paste into the query bar (jq filter or search) goes in at the
  cursor and counts as typed text; before, the paste was dropped. A newline
  in the pasted text folds to a space.

### Functions in the help

* The help (F1) has a sidebar of sections: "All keys" (the help of before),
  one section per keymap context, the fixed keys, the symbols, the commands
  and six sections of functions. `Tab` and `Shift+Tab` open the next and the
  previous section; a click on a row opens it. The search stays and applies
  to the open section. The help is in one column at any width: the two
  columns at ≥ 180 columns are gone.
* The function sections list the template functions
  (`$base64(text)`, `$hmacSha256(key, text)`, ... with the names of the
  arguments), the calls of the send (`$prompt`, `$select`, `$response` and
  its policies), the names a Lua script has (`vars.set`, `render`,
  `request:header`, ... with the phase they run in) and the Lua function
  catalog (`{{ $lua.name(args) }}`), each with a line of introduction.
  `FORMAT.md` stays the full reference.
* The sections read the tables the send runs (`FUNCS`, `PRE_SEND`, `API`), so a
  new function and its help line change one file.
* Two more sections read the same tables: "Dynamic values" (`{{$uuid}}`,
  `{{$timestamp}}`, `{{$timestampMs}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`
  and `{{$processEnv.NAME}}`) and "Scripts tab" (the five sections of the tab,
  the nine sources with what their `expr` selects, the eleven operators with
  their symbol, their word in the request file and what they test).

### Guide and tutorials in the help

* F1 opens on "Start here": what Sendito does, the parts of the screen, the
  start screen, how to move the focus, the keys to know first and where to
  learn more (`FORMAT.md`, `docs/FEATURES.md`, `docs/CLI.md`, `KEYMAP.md`).
  "How it works" explains the
  collection, the request files, folder settings, variables and environments,
  secrets, the steps of a send, the response tabs and the history.
* Eighteen tutorials give the steps for the common tasks: the first request,
  the body types (form, multipart, file, raw), a GraphQL request (query,
  mutation and a subscription over WebSocket), save and organize, docs and
  examples (the Docs tab and the saved examples), environments (with the
  `.env` and `file` sources), secrets and auth, chain requests, read a
  response, watch a request, history and cookies, import and export, a gRPC
  call, WebSocket / SSE / MQTT streams, MCP tools, the request options
  (timeout, redirects, TLS, proxy), run a folder and customize (with the
  external editor and the pager).
* The tutorial "Request options" holds a `{options}` line that becomes the
  table of the Options tab: each field, the request kinds that have it and
  the help line the UI shows under the field (`Field::help`). The table
  comes from the editors, so a new field or help line changes the help.
* The sidebar has four groups: Guide, Tutorials, Keys and Functions. A click
  on a group name does nothing; `Tab` skips the group names.
* The guide and the tutorials show the keys of the current mode and the keys
  that you changed in `[keymap]`. A test fails when a text names an action or
  a `:command` that does not exist.
* Each key section starts with a line that tells where its keys work. The
  fixed keys, the symbols and the commands have a line of introduction.
* The footer, the top bar, the `Ctrl+W` menu and the start screen say
  "F1 help" in place of "F1 all keys".
* `:help <section>` opens the help at the first section whose name starts
  with the text, else has it (`:help grpc`, `:help jq`), else at the section
  whose text has the text as a whole word the most times (`:help xpath`
  opens "Scripts tab", `:help proxy` opens "Request options"). When the
  text of the open section has the text, the search box holds it. No match:
  an error in the status line.
* `Ctrl+W a` (`new_mcp_request`) opens a new MCP request tab, as `:newmcp`
  does.
* The fixed keys of the environment editor name the Type cell (they said
  "Source"). `FORMAT.md` and the features list name the operator symbols
  that the Scripts tab shows (`==` for `eq`, ...).

### More themes

* 26 new built-in themes, 33 in all. 18 follow the palette of a popular
  editor theme: `dracula`, `monokai`, `nord`, `gruvbox`, `one-dark`,
  `catppuccin`, `tokyo-night`, `rose-pine`, `night-owl`, `kanagawa`,
  `everforest`, `github-dark`, `solarized-dark`, `solarized-light`,
  `gruvbox-light`, `catppuccin-latte`, `github-light` and `one-light`.
* 8 solid-color themes have a strong background, a solid selection bar and
  heavy focus borders: `turbo`, `phosphor`, `amber`, `bauhaus`, `crimson`,
  `abyss`, `grove` and `grape`.
* Every built-in theme with RGB colors keeps text at least 4.5:1 (WCAG AA);
  where the original palette does not, the color is a little lighter or
  darker. A test checks every built-in theme.
* The theme list (`:theme`) has a live preview: the screen takes each theme as
  you move to it, Enter keeps it and Esc (or a click outside) goes back to the
  saved theme. Each name shows its kind (dark, light, solid selection, yours);
  typing a kind filters by it. Each row ends with a swatch of that theme's
  colors on its own background.
* Settings: Space or Enter (or a click on the value) on the Theme row opens
  the list, which returns to Settings when it closes; ← → still change the
  theme. The explanation line says so instead of listing every name.
* `:theme <text>` lists the themes whose name holds the text, and the palette
  finds a theme by name without the `:` too ("Theme: dracula"). An unknown
  name says "`:theme` lists them" instead of listing all 33.

### A theme for each environment

* An environment file takes a top-level `theme = "<name>"`: the app shows
  that theme while the environment is active, so production, sandbox and
  local look different. The top bar shows that environment as a solid chip
  in its color.
* An environment without `theme` shows `[ui] theme`. A name that no theme has
  falls back to it with a warning. `collection.toml` cannot have a `theme`.
* `:theme` and Settings save `[ui] theme` and show it until the environment
  changes. Esc in the theme list goes back to the theme in use.
* The environment editor has a Theme line above the `.env file` line. It is
  a choice row, as the Theme row of Settings: `‹ crimson › (12 of 34)` and
  the theme's colors, ← → change the theme, and Space, Enter or a click on
  the value lists the themes. The screen shows the theme of the line while
  the line has the focus. `Ctrl+S` saves it.

### Debug log

* `--debug[=FILE]` writes a debug log for the app and for every command
  (`sendito --debug`, `sendito run F --debug=run.log`). The log holds the
  start line (version, system, command line), the errors and warnings, each
  panic with its backtrace, one line per send (kind, target, status or
  error, time, size, file, environment) and the exit code.
* `:debug [file]` turns the log on in the app; `:debug` again turns it off.
  The status bar names the file.
* The default file is `~/.local/state/sendito/sendito-<UTC time>.log`
  (`$XDG_STATE_HOME/sendito/` when set). The file is readable by its owner
  only. It holds no bodies and no secret values: a send line has the target
  as history keeps it, with the secrets masked.
* When the log is on, the command prints `sendito: debug log: <file>` on
  stderr at the end.

## 0.3.0 — 2026-11-25

### Documentation site

* The documentation is published to GitHub Pages as an mdBook site
  (`.github/workflows/pages.yml`). `make site` builds it into `book/book` and
  `make site-serve` serves it locally.
* New pages: `docs/GUIDES.md` (first collection, login flow, CI with GitHub
  Actions, import from Postman, Insomnia or Bruno, gRPC) and
  `docs/TROUBLESHOOTING.md`.
* README: SSE and MQTT in the overview, the install step uses the directory
  inside the release archive, and a build from source starts with
  `git clone`. The development notes moved to `docs/ARCHITECTURE.md` and
  `AGENTS.md`.
* `docs/CLI.md`: the JSON report shows `path` (the request file) and every
  `kind` value.

### Lua scripts

* Requests and `folder.toml` take Lua 5.4 code in `[scripts.lua]`: `pre` runs
  after the pre-request rows and `post` after the assertions, folder scripts
  first. Every request kind runs them.
* A pre script sets variables and changes the request: `request.url`,
  `request.method`, `request:set_header`/`remove_header` (gRPC metadata),
  `request:set_param`/`remove_param` and `request.body`. What it sets is sent
  as if the file defined it.
* A post script reads `response` (status, headers, body, `json()`,
  `time(phase)`), sets variables and records `test(name, pass)` results next to
  the assertions.
* Helpers: `vars.get`, `vars.has`, `vars.set`, `vars.set_secret`, `render`,
  `hash`, `base64_encode`, `base64_decode`, `json_parse`, `json_stringify`.
  `print` lines appear in the Results tab and as `log:` lines of
  `sendito run`.
* The scripts cannot reach files, the network or processes (no `io`, `os`,
  `package`, `debug`, `load` or `dofile`) and stop at fixed instruction and
  memory limits.
* An error in a pre script stops the send (`sendito run` exits 2); a failed
  test or an error in a post script exits 1.
* The Scripts tab has two new sections, "Pre-request: Lua script" and "After
  response: Lua script", each with a multi-line editor.
* The check for unresolved variables runs the pre phase on a copy, so a
  variable that only a pre script sets is not reported.
* A value a post script sets is a secret when it holds a cookie value or the
  OAuth token of the send, as for an extract rule; `print` masks these values.
* When a pre script fails, the Headers tab shows the request with its secrets
  masked, as after a send.

### MCP servers in the interface

* The MCP servers editor (`Ctrl+W S`, `:mcpservers edit`) and `:mcpadd` write
  to the config file chosen in Settings (global or project), as the OAuth and
  keymap editors do; the title says which file. A server defined in the global
  file is now edited from the interface: switch "Save changes to" to global,
  or open its details with `:mcpedit <name>`, which edits the file that holds
  the server. Nothing is copied from one file to the other.
* Settings has an "MCP servers" row that counts the configured servers; Enter
  opens the editor.
* The details of a stdio server have an Arguments tab, one argument per row:
  an argument keeps its spaces and quotes, which the command line of the
  servers table cannot hold.
* "Save changes to" in Settings is kept in `session.toml` (per user and
  collection), so the editors open on the same file after a start; it starts
  at `global`.

### jq bar

* The jq bar runs the filter 300 ms after the last key, not at each key.
* Ctrl+R in the jq bar shows the body without the filter while you type the
  expression. Ctrl+R again, Enter or Esc turns the filter on.
* The jq bar keys are in the keymap: `jq_complete` (Tab), `jq_history_prev`
  (Up), `jq_history_next` (Down) and `jq_bypass` (Ctrl+R). F1, `KEYMAP.md`
  and the keymap editor list them, and `[keymap]` changes them.

### Copy

* `y` and the other copies also write the local clipboard (`pbcopy` on
  macOS, `wl-copy` or `xclip` on Linux). The copy now works in terminals that
  ignore OSC 52, such as iTerm2 with its default settings: before, the paste
  gave the old clipboard.
* A copy sends its text to the terminal once, not twice.

### Forms and dialogs

* The Will, Auth and Options tabs of an MQTT request label every field (Will
  topic, Will QoS, Will retain, Base64, User name, Password, Client ID,
  Protocol, Clean session, Keep alive); the choices and toggles say what they
  do.
* The environment editor explains the `dotenv` source; the OAuth identities
  editor lists the four grants.
* A help line under the request fields explains the focused field (what it
  does, what an empty value means, the units it takes).
* An empty timeout or gRPC deadline shows the value that applies, e.g.
  "default · 30 s (Settings)".
* Timeouts and deadlines show and take a time with its unit: `30 s`,
  `500 ms`, `2 min`; a bare number is still milliseconds and the files still
  keep milliseconds. This covers the request Options tabs and the timeout
  rows of Settings.
* A password, token, key or secret typed as plain text in a request shows
  "⚠ plain text". `Ctrl+W K` moves it into a secret of the active
  environment (`.sendito/secrets.toml`) and writes `{{name}}` in the field.
* New setting **Hide plain secrets** (`[ui] hide_plain_secrets`, default off):
  such values show as `••••••`; `Ctrl+W *` shows them.
* The MCP servers editor (`Ctrl+W S`) is a list of servers with a form for
  the selected one. The form shows only the fields of the server's kind and
  auth, with labels and a help line: no more `verify_tls` / `client_id` typed
  as field names, and no separate details editor (`Ctrl+O` is gone; `:mcpedit
  <name>` opens the form). Verify TLS is a toggle; the arguments and the
  environment of a stdio server are tables. `Ctrl+T` tests the selected server
  and shows how many tools it has.
* The OAuth identities editor (`:oauth`) uses the same list and form. The
  grant is a choice, and only its fields show (the device URL for device
  code, the username and password for the password grant). `Ctrl+L` signs in.
* F2 on a request's OAuth identity field lists the identities; "New
  identity…" opens the OAuth editor.
* The environment editor has the columns Variable, Type and Value: one field
  per row. The types are `text`, `secret`, `secret key`, `keychain`,
  `keychain key`, `file` and `.env`. A secret or keychain value is typed in
  Value (masked, stored outside the file); a "key" type takes the name of an
  existing entry instead, and `file` and `.env` take the path and the key.
  Changing between a secret type and another clears the Value, so a secret
  never shows as text. An empty Value says whether a secret is set or `.env`
  has the key.
* F2 on the Value of a `file` row, or on the `.env` file line, browses for
  the file: folders open, a file fills in its path (relative to the
  collection, or with `~`). A typed or pasted path still works.
* The environment editor edits the `.env` file of the environment (the
  `dotenv` key) on a line above the table. The line says whether the file
  exists and how many keys it holds; Tab completes the path, and an empty
  line means `.env` at the collection root.
* Settings: **Save to** tabs (Global / Project, Tab switches) replace the
  "Save changes to" row; typing filters the settings; numbers, paths and text
  are edited in place instead of in a separate dialog; `•` marks a value the
  chosen file sets, and "project wins" a global value the project file
  overrides.
* Name prompts show the file the name creates and say at once when the name
  is not valid or taken; the request type shows all six kinds.
* The import dialog says what the text would import (or why it cannot) as
  you type, and Tab completes a path.
* The undefined-variables question has a **Define** button: the environment
  editor opens with a row for each missing variable.
* Pickers say how many items match the filter and mark the matched letters;
  the environment picker shows how many variables each environment has.
* The key bindings editor (`:keymap`) lists every action with its keys,
  grouped as in the help, with a filter. Enter records the new keys (a pause
  of one second keeps them), `Ctrl+A` adds a key, Del restores the default,
  `Ctrl+D` removes the keys. A key that clashes with another action gets a
  warning. Action ids and key names are no longer typed by hand.

### Script sources

* Add six sources for `[[scripts.assert]]` and `[[scripts.extract]]`:
  `time` (milliseconds; `total`, and on HTTP also `ttfb`, `dns`, `connect`,
  `tls`, `download`), `size` (bytes; `total`, `body`, `headers`), `hash`
  (`md5`, `sha1`, `sha256`, `sha512` hex of the body), `xpath` (XPath 3.1 on
  an XML body), `regex` (capture group 1 on the raw body text) and `cookie`
  (a `Set-Cookie` value of the response).
* `Set-Cookie` values of an HTTP response or a WebSocket handshake are now
  masked in assertion results also when the cookie jar is off.
* A saved rule with an empty `expr` no longer writes `expr = ""`.

### Favorites and pinned tabs

* Add favorite requests: `f` in the tree (or `Ctrl+W F` for the current tab)
  adds the request to the favorites or removes it. The favorites show in a
  Favorites section at the top of the tree, with `★` after the name in the
  tree, and on the start screen. A rename or a move keeps a favorite; a delete
  removes it. Favorites are kept per user in `session.toml`.
* Add pinned tabs: `Ctrl+W P` pins or unpins the current tab. Pinned tabs stay
  before the others, show `◆` before the method, and stay pinned after a
  restart.

### Process environment variables

* Add `{{$processEnv.NAME}}`: it reads `NAME` from the environment of the
  Sendito process, in any field. The value is a secret. A variable that is not
  set stays unresolved.

### `.env` variables

* Add the `dotenv` variable source: `{ source = "dotenv", key = "API_TOKEN" }`
  reads a key of a `.env` file (default key: the variable name). The value is a
  secret. Sendito only reads the file.
* An environment file sets the path with a top-level `dotenv = "<path>"`; the
  default is `.env` at the collection root.
* The environment editor offers `dotenv` as a source and shows whether the key
  is set.

### Descriptions

* Add a Markdown `description` to every request kind and to `folder.toml`; the
  root `folder.toml` documents the collection. It is never sent and not
  inherited.
* Add a Docs tab, the last tab of every request and folder tab. Its View
  choice switches between the editor and a rendered preview (headings,
  emphasis, code, lists, task lists, quotes, links, rules and tables).
* Import the descriptions of Postman, Insomnia, Bruno (`docs` blocks) and
  OpenAPI (document, tags and operations) in place of reporting them.

### SSE sessions

* Split HTTP response opening from body collection. Normal HTTP keeps its total
  timeout, decoding, size limit and redirect rules.
* Add a live SSE transport with an opening-only timeout, including redirects.
  It rejects non-200 responses, non-event-stream content and compressed streams.
* Add an incremental SSE parser with UTF-8 replacement, BOM, CR/LF/CRLF, multiline
  data, persistent IDs, retry values and a 1 MiB event limit. No reconnect.
* Add `kind = "sse"` request files with query parameters, headers, inherited auth,
  cookies, scripts, maximum event count and session deadline.
* Add live event lists, payload/jq views, headers, timing and logs to the TUI.
  `:newsse` and Ctrl+W E create requests; `:end` and Cancel stop sessions.
* Headless runs print data lines to stdout and progress to stderr. JSON reports
  include event counts. Folder runs, history and curl/.http exports support SSE.
* Add `[sse] timeout_ms = 30000` and its Settings row. Add 13 SSE wire cases.

### MQTT sessions

* Add `kind = "mqtt"` request files: `mqtt://` and `mqtts://` URLs, protocol
  3.1.1 or 5, client ID (empty generates `sendito-<8 hex>`), user name and
  password or Basic auth, clean session, keep-alive, subscriptions with QoS,
  ordered publishes with text or base64 payloads, retain and an optional Last
  Will.
* Add a live MQTT session to the pipeline: pre-request scripts, a CONNACK
  timeout (`[mqtt] timeout_ms = 30000`, the "MQTT timeout" setting), deadline,
  disconnect, cancel, secret masking, end scripts on the last payload and one
  history entry.
* Add MQTT to the TUI: `:newmqtt`, Ctrl+W M and the new-request dialog; Topics,
  Publish, Will, Auth, Scripts and Options tabs; Messages, Connection, Timing
  and Log responses. Send on an open session publishes the selected Publish
  row; `:end` disconnects and Cancel aborts.
* Headless runs print each payload to stdout and progress to stderr. A deadline
  ends with exit 0; a refused CONNACK ends with exit 2. JSON reports include
  `messages`. curl and `.http` exports refuse MQTT requests.
* The MQTT client sends DISCONNECT before it ends a session on a deadline or a
  disconnect, so the broker does not send the Last Will.
* Add a TLS listener to the test broker and 13 MQTT wire cases. The media add
  `14-mqtt-session.gif` (one recording per feature, not a combined SSE and MQTT
  recording).

### GraphQL body

* HTTP requests have a GraphQL body with separate Query, Variables and Operation
  name editors. Variables must be a JSON object. Empty optional fields stay off
  the wire. Request files preserve drafts and placeholders.
* Postman and Bruno imports keep GraphQL bodies instead of converting them to JSON.
* `:graphqlschema` fetches and caches introspection through the HTTP authentication
  pipeline. It preserves the draft request and refreshes the cache on each command.
* The Query editor completes GraphQL fields, unused arguments and inline-fragment
  types from introspection. It loads missing schemas in the background and does
  not retry a failed load until `:graphqlschema` requests a refresh.

### Folder settings

* **`folder.toml` in a folder** (or the collection root) holds headers, an
  auth, variables and scripts that every request below it inherits. The
  nearest folder's auth wins; a request header replaces a folder header of
  the same name, and a disabled request row stops it; folder variables sit
  between the environment and the runtime variables; folder scripts run
  first. gRPC requests get the headers as metadata; MCP requests inherit
  only variables and scripts.
* **Behaviour change: a request without `[auth]` now inherits** its folder's
  auth. Without a `folder.toml` nothing changes. `type = "none"` turns
  inheritance off and is now written to the file; `type = "inherit"` is
  accepted too. New requests inherit.
* **Folder tab.** `s` on a tree folder (or on a request: its folder) or
  `:folder` opens the folder's settings in a tab with Headers, Auth, Vars and
  Scripts. `Ctrl+S` writes `folder.toml`; empty settings remove the file. The
  tab comes back with the session.
* **What a request inherits is shown.** The Auth tab offers "Inherit" and
  names the folder the auth comes from; the Headers tab lists the folder
  headers under the table.
* **Everywhere a request is sent.** `sendito run` (one request or a folder),
  the curl and `.http` exports and the history use the request as it is
  sent. A `folder.toml` that cannot be read stops the send and names the file.
* **Imports keep folder auth.** Postman folder and collection auth, Bruno
  `folder.bru`/`collection.bru` (auth, headers, pre-request variables) and
  Insomnia folder auth now go to `folder.toml` instead of being copied into
  each request. A request named `folder` is imported as `folder (2)`.

### Import OpenAPI, Swagger and .http files

* **OpenAPI 3.0 / 3.1 and Swagger 2.0**, JSON or YAML: a request per
  operation in a folder per tag, `{{baseUrl}}` and one environment per server,
  path parameters as variables, query and header parameters, bodies from
  their example or a sample of the schema, response examples as saved
  examples, and the security as auth (the document's in the root
  `folder.toml`). OAuth 2 security and external references are reported.
* A schema that refers to itself gives `null` at the second visit, so a
  recursive schema with many such fields does not make a huge sample body.
* **`.http` / `.rest` files**: `###` blocks, `@variables`, `# @name`,
  `# @timeout`, `# @no-redirect`, headers, bodies and the auth forms both
  editors use, with the environments of `http-client.env.json`. A file
  exported by `sendito http` imports back to the same request with basic,
  bearer, API-key or Digest auth; an OAuth, JWT or AWS SigV4 auth comes back
  as the header the export wrote (`Bearer {{…}}` or `AWS …`).
* `sendito import` and `:import` pick the format from the file.

### Saved examples

* **`:saveexample [name]`** saves the response on screen as an example of the
  request, in `<name>.examples/<example>.toml` next to its file (a body that
  is not UTF-8 goes to a `.bin` file). Credential headers are masked.
* **`:examples`** lists a request's examples and shows one in the response
  pane (`example: <name>` in the border); `:examples delete <name>` deletes
  one.
* Renaming, moving, duplicating and deleting a request take its examples
  along; the tree does not show the `.examples` directories, and a folder
  name cannot end in `.examples`.
* Postman saved responses are imported as examples.

### More auth types

* **Digest** (RFC 7616): SHA-256 or MD5, `qop=auth`, `-sess`. The first send
  gets the server's `401` challenge; the request is sent once more with the
  answer, in the same timeout.
* **AWS Signature Version 4** (`type = "awsv4"`): access key, secret key,
  optional session token, region and service. The signature covers the
  request as it is sent (the jar's cookies included); `X-Amz-Date`,
  `X-Amz-Content-Sha256` (s3) and `X-Amz-Security-Token` are added. A
  multipart body cannot be signed.
* **JWT** (`type = "jwt"`): signed at send time with HS256/384/512 (a secret)
  or RS256/ES256 (a PEM key file); `expires_in_s` adds `iat` and `exp`. HTTP,
  gRPC and WebSocket send it as a bearer token.
* The Auth tab has their fields; curl export writes `--digest` and
  `--aws-sigv4`; the `.http` export writes `Digest user password` and `AWS …`;
  a JWT is exported as `{{sendito_jwt}}`. Postman `digest`, `awsv4` and `jwt`
  auth are imported (a JWT private key is reported).
* A gRPC or WebSocket request with OAuth, Digest or AWS SigV4 auth (also when
  it inherits one) fails with a message.

### OAuth grants

* **`grant` in `[oauth.<name>]`**: `authorization_code` (the default, as
  before), `client_credentials`, `password` or `device_code`.
* **client_credentials and password need no sign-in.** A request gets a token
  when it needs one, a new one when it expires or after a `401`; it works in
  CI, also without a keychain. `sendito auth login` checks the credentials.
* **device_code**: `sendito auth login` and `:auth login` show the page and
  the code to enter on another device, open the page and wait for the sign-in.
* The `:oauth` editor has Grant, Username and Password columns; the URL column
  holds the device URL for `device_code`. A plain password gets a warning.

### MCP sign-in from the app

* **Sign in when the server asks.** When an MCP call or the tool list gets a
  `401` with a Bearer challenge, or the saved sign-in is missing or expired,
  the app asks "Sign in now?". Sign in opens the browser, stores the tokens,
  and runs the call (or the tool list) again. A server without an auth table
  gets `type = "oauth"` written to its config file after the sign-in.
* **`:auth login|logout <server>`** signs in to or out of an MCP server in the
  app. An `[oauth]` identity with the same name wins.
* **Auth and Token columns** in the MCP servers editor (`Ctrl+W S`): none,
  bearer (with its token) or oauth. OAuth fields in the file stay as they are.
  A token without `{{variable}}` gets a warning on save.
* **`sendito mcp login <server> [--env <name>]`** renders `{{variables}}` in
  the server URL and the OAuth settings. Tokens are bound to the rendered URL.
* `sendito run` prints `sign in with sendito mcp login <server>` when an MCP
  server asks for a sign-in.

### Config fields in the interface

* **Settings chooses the file.** A "Save changes to" row writes to the global
  file or to the project file (`.sendito/config.toml`). A change saved to the
  global file while the project file sets the same key gets a warning.
* **Typed settings.** HTTP timeout, gRPC deadline, WebSocket and MCP timeouts,
  largest response body, history entries kept, watch interval, proxy, the TLS
  CA, client certificate and key, collection name and skipped directories.
  Enter opens a dialog; the value is checked before it is saved (a proxy URL,
  a PEM file that exists, a number in range). The watch interval is typed now
  instead of chosen from 5 / 10 / 30 / 60. The cookie jar is an on/off row.
* **Collection name warning.** It is always saved to the project file, and the
  dialog and the status say that keychain secrets must be set again.
* **MCP server details.** `Ctrl+O` in the servers table (`Ctrl+W S`) edits the
  env of a stdio server, or the headers, `verify_tls` and OAuth overrides of an
  HTTP server.
* **`:oauth`** edits the `[oauth.<name>]` identities in a table. A plain client
  secret is saved with a warning.
* **`:keymap`** edits `[keymap.all]`, `[keymap.conventional]` and
  `[keymap.vim]`. Saved keys apply at once.

### Command palette

* **Settings in the palette.** Every settings row is a "Setting: …" entry with
  its current value. Enter opens the settings dialog on that row.
* **Commands without `:`.** The search lists the `:commands` too. A command
  that needs an argument puts `:<command> ` in the input and waits for it.
  Rows that hold the typed text as written come first.
* **Pickers.** `:theme` lists the themes, `:auth login` and `:auth logout`
  list the OAuth identities and the MCP servers with OAuth, and `:mcpedit`
  lists the MCP servers and opens the details editor of the one you choose.
* **Cookie jar.** `:cookies` lists the cookies (values masked). Enter on a
  cookie deletes it after a question; the last row clears all of them.
* **New commands.** `:method`, `:bodytype`, `:authtype` and `:grpcmethod` open
  the picker of the active request. `:rescan` reads the collection from disk
  again. `:newenv` creates an environment.

### Pretty XML, HTML, YAML and CSV

* The pretty body view formats XML and HTML (one tag per line, a fold per
  element), YAML (as received, a fold per indented block) and CSV/TSV
  (aligned columns, bold header), with colors for each format.
* The Content-Type chooses the format; without one, `<?xml` and
  `<!doctype html` / `<html` bodies are recognized. A body that does not
  parse in its format shows raw. The jq path and filter stay JSON only.

### Streams and large responses

* **`[ui] stream_messages_kept`** (default 10000, also in Settings): a gRPC or
  WebSocket stream keeps this many messages in the response; the oldest go
  first. The list says "N older dropped" and numbers every message; the
  counts, sizes and timing still cover all of them. The runner no longer
  keeps every event of a session in memory.
* Each stream message costs the same however long the stream is (the size,
  the timing and the live message were recomputed from every event).
* The response viewer draws long and wrapped lines, search matches and the
  JSON path of the cursor without going through the whole document on each
  frame. A growing log wraps only its new lines.
* Undo keeps at most 32 MB of copies per text, in addition to 200 steps.
* `{{variables}}` that reference each other many times render once per name;
  one render stops at 1 MB.
* Extract and assert rules parse the response body once per run.

### Redirects

* **Redirects are followed with the cookie jar enabled.** Each hop gets the
  jar's `Cookie` header for its own URL, and the cookies a redirect response
  sets are stored before the next hop (they were not followed, and a note said
  so).
* **File bodies are sent while they are read** (a request body `< file` and
  multipart file parts), not loaded into memory first. A 307 or 308 redirect
  sends the file again. The bytes on the wire are the same.

### Sidebar

* **Pinned folders.** While the tree scrolls, the folders of the top row stay
  pinned above the list, at most half its height. A click on a pinned folder
  selects it and scrolls the tree to it. The "Pin folders while scrolling"
  setting (`ui.sticky_folders`, on by default) turns it off.

### Fixes

* **A request with a comment after `kind` no longer disappears** from the tree
  and from `sendito run` (`kind = "http" # main`, or a quoted key).
* **Filtering the tree by some non-Latin names no longer crashes** the app.
* **The 401 retry with OAuth stays inside the request timeout**: the first
  send, the token refresh and the retry share it. The error says why the token
  or the refresh failed.
* **OAuth token, discovery and registration requests use `[http] tls` and
  `[http] proxy`**, like the API requests.
* **Two requests that refresh the same OAuth token at once** spend the refresh
  token once; the second uses the new token.
* **An MCP stdio server that prints a line that is not JSON-RPC** to stdout no
  longer breaks the call; the line shows as a log (`stdout: …`). Lines are
  limited to 100 MB (stdout) and split at 64 KB (stderr logs). When a call
  ends, the server's stdin is closed and it gets 0.5 s to exit before it is
  killed.
* **MCP Streamable HTTP**: a keep-alive before the reply in one chunk no longer
  reads as a closed stream; bodies are limited to 100 MB; an SSE body is
  searched once per byte.
* **`sendito import` outside a collection exits with code 3** and writes
  nothing (it made a collection of the current directory).
* Folder paths with `.` or `..` parts are refused (create, move, import).
* The import report dialog is as tall as its wrapped text.
* A search that stops at 100000 matches says so (`match 1/100000+`), and case
  folding is the same on every line.
* **Saves are durable**: request, environment, config, secrets, session and
  cookie files are written to a unique temporary file, flushed, and renamed;
  the directory is synced. History appends are locked across processes and
  written in one piece, so a trim does not drop another process's entry.
  Secret and config edits are locked across processes too, and `secrets.toml`
  keeps values it does not write.
* **A session file that does not parse is kept** as `session.toml.corrupt`
  (with a warning) instead of being overwritten.
* A config file with a literal OAuth `client_secret` is written owner-only.

### Code layout

No change in behaviour.

* **Large files are split by domain.** The send pipeline (`runner/`) has one
  module per protocol plus project, scope, OAuth and history. The CLI commands
  are in `src/cli/`. The HTTP client has `tls`, `proxy`, `timing`, `body` and
  `redirect` modules. The UI tab, overlays, request pane, MCP OAuth and the
  WebSocket session are split the same way.
* **New crate `sendito-widgets`**: the text editor, the editable table, list
  movement, icons and color themes, with no app state.
* **`sendito-ui` reaches HTTP, gRPC, WebSocket and MCP only through
  `sendito-pipeline`**, which re-exports the types the UI reads.
* **Smaller changes per feature.** The fields every request kind has
  (scripts, description) are one `RequestCommon` in the model; the request
  file parser reads them once. The six runners share `response_phase`
  (extracts, assertions, Lua post scripts). A UI snapshot keeps only the pane
  or dialog of its test, and only the layout tests run at 200×60. The
  screenshots and GIFs are regenerated before a release only. The README
  keeps the overview, the install and the quick start; the features are in
  `docs/FEATURES.md`.

## 0.2.0 — 2026-11-24

### Response query bar and body type chips

* **Query bar instead of the jq and search dialogs.** `j` (vim `J`) and `/`
  open a bar on the first row of the response view. The body follows the text
  as you type; the bar shows `2 results`, `match 3/12` or the jq error, and
  the body keeps the last valid result. Enter keeps the text, Esc goes back to
  it, an empty text closes the bar. A body larger than 1 MB is filtered on
  Enter. The `jq: <expr>` label in the bottom border shows only while the bar
  is closed.
* **jq key completion and history.** In the jq bar, Tab completes an object
  key after `.` from the keys in the body; Up/Down walk the expressions used
  in the tab.
* **Pretty view for jq output.** A filter with several outputs shows each
  value formatted, with folding (before: raw text, one value per line).
* **JSON path at the cursor.** The bottom border of the pretty body shows the
  path of the current line (`.items[0].email`). `f` filters the body to that
  value, `Y` copies the path.
* **Stream message list.** gRPC streams and WebSocket sessions with two or
  more received messages show a list next to the body; `[`/`]` or a click
  change the message, and the last one follows new messages (live). Before,
  the body showed only the last message, and each new message removed the jq
  filter.
* **Body type chips.** The HTTP Body tab shows all body types as chips with the
  `Content-Type` the body adds on the right. A click on the `✗ JSON` error in
  the editor's border moves the cursor to it.

### URL card

* **The URL strip is a card.** A border in the colour of the request kind
  (the HTTP method, or gRPC, WebSocket, MCP) holds the endpoint; its title
  names the protocol (`HTTP`, `GRPC`, `WS`, `MCP`), shows `●` while the request is unsaved and `↻ 5 s` while a
  watch runs. A screen with fewer than 16 rows for the panes keeps one row.
* **One button for Send and Cancel.** It shows `▶ Send ^⏎` while nothing
  runs and `■ Cancel ⠋ 1.2s` during a call (a click or Enter cancels). An open
  stream keeps `▶ Send message` and adds a small `■` that stops it. The
  always-visible, dim Cancel button is gone.
* **Variable preview.** Without focus, the endpoint shows what its
  `{{variables}}` become (`→ http://localhost:8080/users`), dim, or
  `→ undefined: name` in red. Secrets and `$dynamic` values stay as written.
* The gRPC method and MCP tool chips are as wide as their text (`▾` next to
  it). The file path moved to the bottom border of the Request pane, so the
  top border holds only the sub-tabs. A WebSocket request's empty URL shows
  `ws://host:port/path`.

### Footer and Ctrl+W menu

* **One footer row.** The hint row and the status line are now one row: status
  segments on the left, key hints on the right. The panes get the row back.
  Key names are short (`^S`, `⏎`, `⇧Tab`), and the hints end with
  `^W menu · F1 all keys`. A note replaces the hints for a few seconds.
* **Ctrl+W menu.** After `Ctrl+W`, a box lists every key that can follow, by
  group, built from the keymap (your overrides show). A click on an entry runs
  it. The old fixed line ("h/j/k/l focus · n/p tab …") is gone; it was
  incomplete and also showed for vim prefixes such as `g`.
* **`[ui] hints`** (`full`, `short`, `off`; also in Settings) sets how many
  hints the footer shows. The default is `short`.

### Review fixes

* **The MCP server editor and `:mcpadd` write only the project's servers.**
  They used to copy every server of the merged config, the global file's
  included (with any literal token), into the versioned project file. While
  the project config has an error they write nothing (they used to read no
  servers and then delete them all).
* **A secret that did not load stops the send.** In the UI the send asks first
  (and a watch stops), with its own "Send anyway"; `sendito run` exits `3`. This
  holds also when the collection defines the same name (whose value used to be
  sent instead), when the name is used inside another variable's value, when
  the active environment file cannot be read, and for the MCP server
  configuration a tool call uses (URL, headers, bearer token, command,
  arguments, environment).
* **No secret leaks in output.** Assertion results (`actual` and the label) are
  masked in every protocol, not only HTTP and WebSocket; a gRPC failure message
  (a connect error names the resolved target) and a WebSocket close reason are
  masked before history and the UI see them; the request as sent (Headers tab,
  the WebSocket "connecting to" line, the gRPC "at" line in the UI and in
  `sendito run`) masks a secret in the URL or a header; WebSocket handshake
  `Set-Cookie` values are masked as on HTTP responses; a syntax error in `secrets.toml` names the line and the reason, not
  the line's text. `session.toml` and `history.jsonl` are written `0600`.
* **OAuth tokens stay with their server.** Stored tokens record the MCP server
  URL as configured, or the HTTP token endpoint; another server in the config
  gets no token and a "sign in again" message. A refresh whose token cannot be
  saved still serves the request. The login callback drops idle browser
  connections, and `http://[::1]` counts as loopback.
* **`sendito run`.** The body on a redirected stdout is byte-exact (the line
  break is added only on a terminal); a body cut at `max_body_mb` prints a
  warning; a secret that did not load counts as unresolved (exit `3`) instead of
  sending `{{name}}`; `--no-cookies` also applies to WebSocket requests.
* **curl import and export.** An option's value is never split (`-d -10`) or
  read as the URL (`-D file`, `-c jar`, `--socks5 h`, …; many more options are
  known); `--oauth2-bearer` imports bearer auth. Export quotes the method, and a
  typed text part as `name="value";type=…`, so curl never reads a file for a
  value that starts with `@` or `<`. `.http` export keeps header values on one
  line and warns about a body line that starts with `###`.
* **gRPC.** Loading the schema and connecting are bounded by `[http]
  timeout_ms` and stop on Cancel, so a server that never answers reflection
  cannot hang a run; a call that ends with no status is `UNKNOWN` (2), not OK.
* **WebSocket.** A write that the peer never reads ends at the deadline or the
  close timer instead of blocking the session; `ws://[::1]` works; a deadline
  after your own close no longer sends a second Close frame.
* **MCP.** A request from the server with the same id (such as `ping`) is no
  longer taken as the reply; blank lines on stdio are skipped; a configured
  `Authorization` header wins over the bearer or OAuth token (OAuth is then not
  needed).
* **Requests.** An auth header that a request header replaces is never sent,
  so its variables no longer count as unresolved (HTTP, gRPC, WebSocket); a
  multipart body removes every `Content-Type` row; gRPC and
  WebSocket targets match their scheme in any case (`HTTPS://`).
* **Files.** `sendito init` appends to a `.gitignore` that is not UTF-8 instead
  of replacing it; one bad line in `history.jsonl` no longer hides (and, at the
  next trim, deletes) the entries after it; a folder symlink that leads back up
  the tree is not followed, and a folder duplicate copies links as links; a
  setting changed in the UI keeps the comments of the config file; an
  environment cannot be named `runtime` (an import renames it).
* **Terminal UI.**
  * No crash on a non-ASCII method in a request file.
  * The environment editor keeps unsaved edits on `Ctrl+N` and on an outside
    click of the "New environment" prompt, and never writes over an environment
    file that cannot be read.
  * `:wq` on an unnamed request leaves the name prompt up.
  * Saving the response body saves the bytes received, not the jq output; a jq
    filter with endless output (`repeat(1)`) stops instead of freezing the UI.
  * The history list keeps its selection when new entries arrive, and saving an
    entry saves the one you chose.
  * A curl import that fails keeps the dialog and the pasted text.
  * `Ctrl+W x` cancels the request in view before background jobs.
  * The MCP server editor refuses two servers with one name.
  * New tabs get the lowest free "untitled N" name.
  * The Mouse setting turns capture on or off at once.
  * Closing the last tab shows the hidden sidebar so focus has a place.
  * Search and wrap keep the cursor on its line in the response viewer.
  * Control characters in a field are drawn as spaces, never sent to the
    terminal; a tab takes one column.
  * A paste into the environment or MCP editor counts as an edit (Esc asks);
    the environment editor refuses two variables with one name.
  * Watch repeats keep the response view: the last response stays until the
    next one arrives, and the view mode, wrap, jq filter and position carry
    over.
  * Completing inside an existing JSON key replaces the whole key and keeps
    its value.
  * `:curl!` and `:httpfile!` warn when a secret did not load.
  * Opening a WebSocket request focuses its URL, not the static badge.
  * Format JSON (`Ctrl+W f`) works on WebSocket messages; the MCP Args tab
    shows its "set" marker; picking another MCP tool replaces the previous
    tool's argument template.

### Hardening

* **Redirects to another origin no longer carry authentication.** A followed
  redirect that changes the scheme, host or port leaves `Authorization`,
  `Proxy-Authorization`, `Cookie`, `Cookie2`, `WWW-Authenticate` and the headers
  the Auth tab added behind; one that turns the request into a body-less `GET`
  also drops the payload headers. Same-origin redirects resend everything, and
  307/308 keep the method and body as before. Corpus case 48 (HTTP) checks the
  bytes; `FORMAT.md`, `docs/FEATURES.md` and the correctness reviewer's rules
  say so.
* **Secret files are private.** `.sendito/secrets.toml` and a secret that reads
  a file are written `0600` on Unix, and tightened to `0600` when a looser one
  is read.
* **Echo masking covers encoded copies.** A secret is masked in what a server
  sends back when it appears as sent, JSON-escaped, or percent-encoded as a form
  field or a query component (either hex case). `docs/DEBT.md` lists the
  encodings still not recognised.
* **The terminal is restored when the UI panics.** The panic hook leaves the
  alternate screen, raw mode, bracketed paste, the window title and mouse
  tracking before the message is printed.
* **New crate `sendito-pipeline`.** `runner` (the send pipeline the TUI and
  `sendito run` share) and the response document model move out of
  `sendito-ui`; `sendito_ui::runner` stays as a re-export. Line coverage now
  measures every crate but the UI and the testkit, by the whole test suite, so
  the pipeline and the CLI count (`make cov`, CI, `docs/reports/coverage.md`).
* **Toolchain and CI.** `rust-toolchain.toml` pins Rust 1.100.0 for CI, the
  release build and local runs; GitHub Actions are pinned to commit SHAs; the
  release workflow lints and tests before it builds; `cargo deny` warns on
  duplicate dependency versions (16 today); `cookie` is 0.18.3
  (RUSTSEC-2026-0594; Sendito does not fork or use private cookies). The theme
  flow test no longer assumes a true-color terminal.
* **Narrower commands and a documentation check.** `make check`, `make lint` and
  `make test` take `P=<package>` to run on one crate, and `make test` takes
  `F=<name>` to run the tests whose name contains it (it fails when none does).
  `make docs` runs `tests/docs.rs`, which fails when a path, a `file::symbol`,
  a `make` target or a link cited by `AGENTS.md`, `README.md`, `FORMAT.md` or
  `docs/` no longer exists. `AGENTS.md` sends each kind of change to the files
  to open and the section to read.

### WebSocket

* **WebSocket requests** (`kind = "websocket"`): a session per request, like a
  gRPC call. The handshake carries the request's headers, subprotocols, auth and
  (optionally) the cookie jar; `wss://` uses `[http.tls]`; an `http(s)://`
  `[http] proxy` is tunnelled with `CONNECT` (an `https://` proxy over its own
  TLS). A JSON document of strings and `{ "binary": "base64" }` objects (with
  `{{variables}}` rendered) is sent on connect, and on an open session Send
  pushes one more frame while `Ctrl+W d` starts the close handshake. Frames
  arrive live in the Log tab; the Handshake and Timing tabs report the upgrade
  response and the frame counters, the last text frame is the Body, and scripts
  see the close code as `status`. New crate `sendito-ws` (tokio-tungstenite), a
  WebSocket echo server in `sendito-testkit`, 12 corpus cases checked byte for
  byte, and `sendito run` support (text frames on stdout, exit `2` unless the
  session closes with `1000`). `curl ws://…` is refused with a pointer to
  `:newws`; SOCKS proxies and `proxy = "env"` are refused for sessions
  (`docs/DEBT.md`).

### jq response filter

* **jq filtering of the response body**: `j` (conventional) / `J` (vim) or
  `:jq [expr]` filters the JSON body with a real jq expression (the `jaq`
  library): paths, pipes, `select`, `map`, slicing, arithmetic, regex — for
  HTTP, gRPC messages and MCP results alike. The filter is display-only:
  assertions, extracts, history and re-sends always see the full body, an
  empty expression restores it, and a new response clears it. The body
  border shows `jq: <expr>` while a filter is active; several outputs print
  one JSON value per line as raw text (no pretty view). `halt`, `halt_error`
  and `stderr` are removed
  from the builtin set (they would exit the process or write to the
  terminal). The new dependency raises the minimum Rust version to 1.89
  (README and DEBT updated). The wire is unchanged.

### Completion

* **Autocomplete for gRPC and MCP.** The message editor (`Message` for gRPC, `Args`
  for MCP) suggests the object keys at the cursor — from the proto descriptors or
  from the tool's `inputSchema` — aware of the nesting level and skipping keys that
  are already present; the gRPC method field (now editable, `Service/Method`) and the
  MCP server and tool fields complete their names too. It opens on `Ctrl+Space` or by
  itself at a key position, filters as you type, inserts with `Enter`/`Tab` (inside
  the new value) and closes with `Esc` (or when the cursor or the focus moves
  away, or a dialog opens). A schema or tool list that is not loaded yet is fetched in the
  background; a load that fails is reported in the popup and the status line and
  is only retried when asked. `KEYMAP.md` gains the `complete` action; the wire is
  unchanged.

### Documentation

* **Rewritten documentation.** The README is now a showcase with the hero image,
  a gallery of the twelve flow recordings (previously never referenced) and
  screenshots in each feature section. New reference pages cover the whole
  surface: `docs/FEATURES.md` (every feature), `docs/CLI.md` (every subcommand,
  flag, exit code and the JSON report), `docs/ARCHITECTURE.md` (crates, the send
  pipeline, the test layers) and `docs/README.md` (the index). `docs/media/README.md`
  documents the screenshot/GIF pipeline. The previously undocumented `-i`,
  `--no-history`, `--no-cookies`, `--allow-unresolved`, `--include-secrets`,
  `--into`, `theme --collection` and the hidden benchmark flags are now written
  down, and stale claims were corrected (the non-existent `vendor/` license
  note, the coverage figure, the crate descriptions, the settings table and the
  VHS note).

### Folder runs

* **`sendito run <folder>`** (or `.` for the current folder, which at the
  collection root is the whole collection) sends every request below it in
  tree order and prints one `PASS`/`FAIL`/`ERROR` line per request plus a
  summary. Variables flow forward: a value extracted by one
  request is available to the next, so a login and its dependent calls can run
  as one command in CI. `--fail-fast`, `--report json` (structured summary on
  stdout) and aggregated exit codes (0/1/2/3) are new; sending a single request
  is unchanged. `docs/DEBT.md` notes the limits (no parallelism, no JUnit).

### Custom CA and mutual TLS

* **`[http.tls]`**: `ca` replaces the platform roots with your own PEM file
  (private CAs), and `client_cert` + `client_key` present a client certificate
  for mutual TLS — used by HTTP requests, gRPC connections and MCP servers
  over Streamable HTTP. Paths are relative to the collection root (`~/`
  expands); a `client_cert` without `client_key` (or the reverse) warns at
  startup. Nothing changes for collections without the table, and a request's
  `verify_tls = false` still skips server verification entirely.

### Proxy

* **HTTP proxy (`[http] proxy`)**: HTTP requests and MCP servers over
  Streamable HTTP can go through a proxy — a URL such as
  `http://proxy.corp:8080` (also `https://`, `socks4://`, `socks4a://`,
  `socks5://`, `socks5h://`, credentials allowed in the URL) or `"env"` to
  read `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` / `NO_PROXY` at send time
  with curl's precedence. Unset keeps the client's default discovery: the same
  variables, `NO_PROXY` included (the OS proxy settings are not read).
  Nothing changes on the wire. gRPC does not use the proxy
  (docs/DEBT.md). A failed `-x`/`--proxy` curl import now points at the setting
  instead of ignoring it silently.

### Response decoding and watch

* **Automatic response decompression**: responses with `Content-Encoding: gzip`,
  `deflate` (zlib and raw) or `br` are decoded for display, extraction,
  assertions. Sendito still never sends `Accept-Encoding` — nothing
  changes on the wire; the body is decoded only when the server chose to
  compress. The response border shows the encoding and the wire size
  (`45.6 KB ← gzip 1.2 KB`), and `sendito run` notes it on stderr. Other codings
  or a corrupt stream are shown as received.
* **Watch (`Ctrl+W m`, `:watch [s]`)**: re-sends the active HTTP request every
  few seconds (`ui.watch_interval_s`, default 5, changeable in Settings), even
  when another tab is active. The status line shows `↻ 5 s`; the Timing tab
  gains a sparkline with one mark per send (`✗` for errors and status 400+).
  Cancelling, closing the tab, switching environment or leaving variables
  unresolved stops it. Watch repeats are not written to History.
* **`.http` export (`:httpfile`, `sendito http <request> --env <env>`)**: the
  request as a JetBrains HTTP client / VS Code REST Client file — method, URL,
  headers, JSON/raw bodies inline, file bodies as `< path`, multipart written
  with an explicit boundary. `# @timeout` and `# @no-redirect` directives carry
  the request options. Secret variables stay as `{{placeholders}}` unless
  `:httpfile!` / `--include-secrets`.
* **Cookie jar**: opt in per request or collection; cookies are isolated per
  environment, matched with public-suffix protection, and stored in a private,
  gitignored file. `:cookies` lists them without values; `:cookies delete <number>`
  or `:cookies clear` removes them. Redirects are not followed while enabled.
* **HTTP OAuth 2**: named identities use authorization code and PKCE, with tokens
  in the keychain isolated per environment. `sendito auth login|logout` and
  `:auth login|logout` manage them; 401 triggers one refresh and retry.
* **Bruno and Insomnia import**: folders, supported HTTP requests and selectable
  environments can be imported from a Bruno directory or an Insomnia v4/v5 JSON
  export. Unsupported data and secret environments are reported. Imported
  environments whose name is taken get a unique name, and existing collection
  variables are kept rather than overwritten; both are stated in the report.

### MCP tools

* **MCP requests**: a new `kind = "mcp"` request calls one tool on a server from
  `[mcp.servers]` in the collection config, over a child process (stdio) or
  Streamable HTTP. `sendito-mcp` speaks JSON-RPC 2.0 (`initialize`,
  `notifications/initialized`, `tools/list`, `tools/call`), accepts JSON and SSE
  responses, and follows list cursors.
* **Discovery**: F2 on the server field picks a configured server; F2 on the tool
  field lists the server's tools and, when the arguments are still empty or `{}`,
  fills a template from the tool's input schema.
* **Auth**: a static bearer (with `{{variables}}`) or OAuth 2.1 with PKCE,
  discovery and dynamic client registration. `sendito mcp login <server>` /
  `sendito mcp logout <server>` manage tokens in the OS keychain; a `401` refreshes
  and retries once.
* **CLI**: `sendito run` calls the tool and prints the pretty JSON result; exit 0
  on success, 1 on `isError`, 2 when the call fails. `sendito mcp login|logout`.
* **Scripts and history** work as for HTTP and gRPC; secrets echoed by a tool are
  masked in the UI, the body and the history.
* The wire-level corpus gained 5 MCP cases (JSON, SSE, bearer, empty arguments,
  `isError` and `tools/list` pagination) checked byte for byte.

### Visual redesign

The same features in a new layout, with more themes and room for your own.

* **Layout**: the URL has its own strip above both panes (method chip, highlighted
  `{{variables}}`, Send); pane tabs sit in the pane's top border with the request's
  folder path on the right; the bottom border shows `✓ JSON` / `✗ JSON: line, col`,
  `Ln, Col`, the view mode and the position; scrollbars are drawn in the border.
* **Top bar and status line**: open tabs as pills with a spinner while a request
  runs, an environment chip colored by name (prod red, staging/qa/test yellow,
  local/dev green), hints as key caps. The status line drops the `│` separators,
  shows the environment only in the top bar and the last request only while the
  Response pane is hidden; messages appear in a chip with an icon.
* **Themes**: two new built-in themes, `ember` (warm dark) and `linen` (warm light);
  the existing ones refined. **User themes** as TOML files in the config folder or
  the collection (`docs/THEMES.md`), extending another theme. `sendito theme list`,
  `sendito theme print <name>`, and `:theme <name>` / `:theme reload` in the palette.
* **Icons**: `ui.icons = "nerd"` (Settings → Icons) uses Nerd Font icons; the default
  `unicode` set works with any font.
* **Editors and viewers**: line numbers and a current-line highlight in editors,
  JSON validation as you type, line numbers in the response body, tables with
  zebra rows and `[✓]`, a waterfall chart in Timing, centered empty / waiting /
  error states.
* **Sidebar**: tree connectors, the filter match highlighted, request and folder
  counts in the border, history grouped by day with the status in color.
* **Dialogs** open over a dimmed screen with a shadow (`NO_COLOR` still clears it);
  the command palette highlights the matched letters; Help has colored sections and
  two columns on screens 180 columns wide or more; Settings is grouped and shows a
  color sample.
* **Start screen**: a wordmark, what the collection holds, the keys to get going and
  the most recent requests (clickable).
* Hover feedback for the mouse, a bar cursor while typing (block in vim NORMAL), and
  the window title shows the open request and the collection (restored on exit).
* Nothing else changes on the wire: the corpus of 44 HTTP and 15 gRPC requests is
  byte-for-byte the same, apart from the version in the gRPC `user-agent`
  (`sendito/0.2.0`).

## 0.1.0 — first release

A terminal API client for HTTP and gRPC.

* **Requests as files**: TOML request files in a collection folder (format in
  `FORMAT.md`), a request tree with create, rename, move (also by mouse drag), delete,
  and a filter.
* **HTTP**: all methods and custom ones, params, headers, JSON / raw / form /
  multipart / file bodies, Basic / Bearer / API key auth, redirects, TLS options,
  timeout, response viewer (pretty / raw / hex, JSON folding, search, save body) and
  a DNS / connect / TLS / first-byte timing breakdown.
* **gRPC**: schema from server reflection or `.proto` files, message templates, unary
  and streaming calls (several messages per stream), metadata, deadlines, a Log tab.
* **Environments** with plain, local-secret, OS keychain and file sources; secrets are
  masked in the editor, in echoed responses and in history; undefined variables are
  highlighted and confirmed before sending.
* **Scripts without code**: pre-request variables, extracted variables (JSONPath,
  header, status) and assertions, shown in the Results tab.
* **History** (open a copy, resend, save to the tree), **Postman v2.1 import** with a
  report of everything not imported as-is, **curl import and export**.
* **Interface**: command palette, vim mode, mouse support, two themes plus ansi and
  high-contrast, sidebar on either side, pane zoom, session restore, a key map you can
  change (`KEYMAP.md`).
* Built on the official `reqwest` and `hyper` crates. Two wire differences follow
  from that (`Accept: */*` is added when the request defines none; HTTP/1 header
  names are Title-Cased) and are listed with other known limits in `docs/DEBT.md`.
* Linux x86_64 and macOS arm64 builds. Terminal size from 120×40 is what the
  screenshots, recordings and tests cover.
* Verified against a wire-level corpus (44 HTTP and 15 gRPC requests whose exact
  bytes are compared), UI flow and snapshot tests, and two rounds of independent
  review; see `docs/reports/`.
