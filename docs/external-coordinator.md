# External coordinator (experimental)
An assistant outside the supported coding clients may coordinate existing
sessions through the local app channel. It does not acquire an existing
Claude Code or Codex identity, and does not need a model API key.

In the local Agent HUD Settings, open **Agents** and find the **External
coordinator** section. Turn on **Enable agent messaging**, then choose specific
sessions and a coordinator name and click **Grant selected sessions**.
The native host generates a random bearer token valid for 30 minutes.
Issuing a grant replaces the old grant. Revoke it in Settings at any time.
The grant is held in memory and is lost when the app closes.

Use an application that you trust on the same computer. The token is a
credential; do not put it into a chat, tool log, command-line argument,
repository, or web page. Do not expose the local app channel to a network.
The local OS account is the trust boundary; this is not remote authentication.

A client can launch the installed engine with `--app-channel` and exchange
newline-delimited JSON requests over stdin/stdout. A coordinator uses a new
explicit `coordinator_call` method, not the normal agent caller metadata
path. Each request passes its grant in `params.token`. The following examples
omit the real token:

```json
{"id":1,"method":"coordinator_call","params":{"token":"<private token>","name":"list_sessions","arguments":{}}}
```

```json
{"id":2,"method":"coordinator_call","params":{"token":"<private token>","name":"send_message","arguments":{"to":"<granted session ID>","text":"Review the test failure and report back.","request_id":"<new UUID>"}}}
```

Reuse the same UUID only when retrying an uncertain send of the same text to
the same session. A receipt means the request was accepted or held; it does
not prove the target completed its work.

```json
{"id":3,"method":"coordinator_call","params":{"token":"<private token>","name":"get_replies","arguments":{"id":"<message receipt ID>","again":true}}}
```

The target must explicitly send a reply using the existing agent-message
reply mechanism. The host retains it for the coordinator to read. Owner
settings still govern which coding clients accept messages and whether replies
are requested. No session creation, steering, approval, model changes,
permission changes, archive/restore, unrelated transcripts or other session
IDs are granted. Revocation stops new requests; it does not unsend a delivered
message or cancel work already requested.

Native app integration and delivery need end-to-end Windows testing before
this experimental feature is distributed.

## Trusted coordinator pairing (Windows, opt-in)

For a trusted local coordinator that works across sessions, use **Trusted
coordinator pairing** in Settings → Agents. Enter a descriptive name and
select one to eight exact agent/project groups, then click **Pair selected
projects**. This is separate from the temporary grant above; neither is
automatically enabled. Pairing covers current and future unarchived root
sessions whose agent source and Agent HUD project ID exactly match the
approved group. A repository group includes its worktrees. Unassigned
sessions cannot be paired. This is broader than a single-session grant; use
temporary grants for one-off or sensitive work.

A new random credential and the approved scope are stored in the signed-in
Windows user's Credential Manager, non-roaming and namespaced by the native
Agent HUD data directory. The app and local engine read that one record;
the token is never returned to the Settings UI or printed by the engine.
Pairing survives app and Windows restarts. It is not available on other
platforms yet. No remote listener or new agent identity is created.

**Security boundary:** any software running under that Windows user may
access that user's generic credentials. The pairing name is a human-readable
label, not cryptographic proof of a specific assistant account. Pair only
projects the owner is comfortable sharing with trusted local software.
This feature does not grant an assistant access to the computer; its existing
authorized local execution connection is still needed. Never forward the
app channel to a network or store the credential in a chat, file or log.

Launch the installed local engine with `--paired-coordinator` and send JSON
lines on stdin (the engine internally supplies its own stored credential).
The transport allows only these three requests; providing a token or caller
identity is rejected.

```json
{"id":1,"method":"coordinator_call","params":{"name":"list_sessions","arguments":{}}}
{"id":2,"method":"coordinator_call","params":{"name":"send_message","arguments":{"to":"<authorized session ID>","text":"Review the tests.","request_id":"<new UUID>"}}}
{"id":3,"method":"coordinator_call","params":{"name":"get_replies","arguments":{"id":"<receipt>","again":true}}}
```

Host authorization re-reads the record each time; turning off agent messaging
or local tools blocks calls. **Revoke trusted pairing** deletes the record.
**Replace trusted pairing** rotates the credential and identity and replaces
the scope; previous receipts are not accessible through the new identity.
Messages already queued or delivered are not unsent. Temporary grants have
their own revoke control. Agent HUD's existing message timeline shows sent
messages and replies attributed to the coordinator. The app must be open
and the computer online for actual coordination; pairing does not wake a
powered-off machine. On uncertain delivery reuse the same request UUID only
for precisely the same target and message.

Before distribution, run the native Windows credential round-trip test,
the browser Settings integration test, and a live end-to-end test: pair an
approved project, list/send/reply, create a new allowed session, verify
unrelated sessions are absent and denied, restart the app, verify the
same pairing works, then revoke and verify all paired requests fail.
