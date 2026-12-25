//! A grant for a local external coordinator. The grant is deliberately
//! separate from caller metadata: knowing a session ID never grants access.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(super) const CLIENT: &str = "external-coordinator";
const MAX_TEXT: usize = 32_768;
const LEASE: Duration = Duration::from_secs(30 * 60);

pub(super) struct Grant {
    token: String,
    id: String,
    scope: Scope,
    expires: Option<Instant>,
}

enum Scope {
    Sessions(Vec<(String, String)>),
    Projects(Vec<(String, String)>),
}

#[derive(Serialize, Deserialize)]
struct PairingRecord {
    version: u8,
    name: String,
    token: String,
    id: String,
    projects: Vec<(String, String)>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-'))
}

fn valid_projects(projects: &[(String, String)]) -> bool {
    !projects.is_empty()
        && projects.len() <= 8
        && projects.iter().all(|(source, project)| {
            !source.is_empty()
                && source.len() <= 64
                && !project.is_empty()
                && project.len() <= 1024
                && project != "unassigned"
                && !matches!(project.as_str(), "~" | "/" | "\\")
        })
}

fn credential() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

impl PairingRecord {
    fn validate(&self) -> Result<(), String> {
        let prefix = format!("external-coordinator:{}:", self.name);
        if self.version != 1
            || !valid_name(&self.name)
            || !valid_projects(&self.projects)
            || self.token.len() != 64
            || !self.token.bytes().all(|b| b.is_ascii_hexdigit())
            || !self
                .id
                .strip_prefix(&prefix)
                .is_some_and(|id| Uuid::parse_str(id).is_ok())
        {
            return Err("Invalid coordinator pairing record".into());
        }
        Ok(())
    }
}

pub(super) fn issue_pairing(name: &str, projects: Vec<(String, String)>) -> Result<Value, String> {
    let record = PairingRecord {
        version: 1,
        name: name.into(),
        token: credential(),
        id: format!("external-coordinator:{}:{}", name, Uuid::new_v4().simple()),
        projects,
    };
    record.validate()?;
    let bytes = serde_json::to_vec(&record).map_err(|_| "Could not encode pairing")?;
    agent_hud_runtime::coordinator_pairing::write(
        &agent_hud_runtime::local_tools_directory()?,
        &bytes,
    )?;
    Ok(status(&record))
}

fn load_pairing() -> Result<Option<PairingRecord>, String> {
    let Some(bytes) =
        agent_hud_runtime::coordinator_pairing::read(&agent_hud_runtime::local_tools_directory()?)?
    else {
        return Ok(None);
    };
    let record: PairingRecord =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid coordinator pairing record")?;
    record.validate()?;
    Ok(Some(record))
}

fn status(record: &PairingRecord) -> Value {
    json!({"supported": true, "paired": true, "name": record.name, "projects": record.projects})
}

pub(super) fn pair_status() -> Result<Value, String> {
    if !agent_hud_runtime::coordinator_pairing::SUPPORTED {
        return Ok(json!({"supported":false,"paired":false}));
    }
    Ok(load_pairing()?
        .as_ref()
        .map(status)
        .unwrap_or(json!({"supported":true,"paired":false})))
}

pub(super) fn revoke_pairing() -> Result<Value, String> {
    agent_hud_runtime::coordinator_pairing::delete(&agent_hud_runtime::local_tools_directory()?)?;
    Ok(json!({"supported":true,"paired":false}))
}

pub(super) fn paired_grant() -> Result<Grant, String> {
    let record = load_pairing()?.ok_or("No owner-approved coordinator pairing")?;
    Ok(Grant {
        token: record.token,
        id: record.id,
        scope: Scope::Projects(record.projects),
        expires: None,
    })
}

impl Grant {
    /// Only the owner's native settings UI should call this constructor.
    pub(super) fn issue(
        name: &str,
        targets: Vec<(String, String)>,
        now: Instant,
    ) -> Result<Self, String> {
        if !valid_name(name) {
            return Err(
                "Coordinator name: 1–32 letters, numbers, spaces, underscores or hyphens".into(),
            );
        }
        if targets.is_empty() || targets.len() > 20 {
            return Err("Choose between one and twenty sessions".into());
        }
        Ok(Self {
            token: credential(),
            id: format!("external-coordinator:{}:{}", name, Uuid::new_v4().simple()),
            scope: Scope::Sessions(targets),
            expires: Some(now + LEASE),
        })
    }

    pub(super) fn token(&self) -> &str {
        &self.token
    }

    pub(super) fn session_id(&self) -> &str {
        &self.id
    }

    pub(super) fn authorized(&self, token: &str, now: Instant) -> bool {
        if self.expires.is_some_and(|expires| now >= expires) || token.len() != self.token.len() {
            return false;
        }
        let diff = self
            .token
            .bytes()
            .zip(token.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        diff == 0
    }

    fn permits(&self, session: &Value) -> bool {
        let source = session["source"].as_str().unwrap_or_default();
        let (targets, key) = match &self.scope {
            Scope::Sessions(targets) => (targets, "id"),
            Scope::Projects(targets) => (targets, "project"),
        };
        session[key]
            .as_str()
            .is_some_and(|key| targets.iter().any(|(s, i)| s == source && i == key))
    }

    /// Produce a narrowly scoped operation for the host. Never pass through
    /// arbitrary caller metadata, session actions or model/permission choices.
    pub(super) fn authorize(
        &self,
        request: &Value,
        snapshot: &Value,
        now: Instant,
    ) -> Result<Value, String> {
        if !self.authorized(request["token"].as_str().unwrap_or_default(), now) {
            return Err("Coordinator grant missing, expired or invalid".into());
        }
        if snapshot["settings"]["agentMessages"] != true {
            return Err("Agent messaging is disabled".into());
        }
        let caller = json!({"client":CLIENT,"sessionId":self.id});
        let args = &request["arguments"];
        match request["name"].as_str() {
            Some("list_sessions") => {
                let sessions: Vec<_> = snapshot["sessions"].as_array().into_iter().flatten()
                    .filter(|s| s["parentId"].is_null() && s["archived"] != true)
                    .filter(|s| self.permits(s))
                    .map(|s| json!({"id":s["id"],"source":s["source"],"title":s["title"],"state":s["state"]}))
                    .collect();
                Ok(json!({"sessions":sessions}))
            }
            Some("send_message") => {
                let to = args["to"].as_str().ok_or("Specify a granted session")?;
                let text = args["text"]
                    .as_str()
                    .filter(|text| !text.trim().is_empty() && text.len() <= MAX_TEXT)
                    .ok_or("Message must contain 1 to 32768 bytes")?;
                // Require a unique, live root target, not an alias or archived session.
                let mut sessions = snapshot["sessions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|s| s["id"] == to);
                let session = sessions.next().ok_or("Target session unavailable")?;
                if sessions.next().is_some()
                    || !session["parentId"].is_null()
                    || session["archived"] == true
                    || !self.permits(session)
                {
                    return Err("Target session is not authorized".into());
                }
                // Scope retry identifiers to this grant. No collision with the
                // journal of a different caller is possible through this API.
                let request_id = args["request_id"]
                    .as_str()
                    .ok_or("request_id is required")?;
                let request_id =
                    Uuid::parse_str(request_id).map_err(|_| "request_id must be a UUID")?;
                Ok(
                    json!({"name":"send_message","caller":caller,"call":format!("{}:{}",self.id,request_id),
                    "arguments":{"to":to,"text":text,"delivery":"queue","require_reply":true,"expected_source":session["source"]}}),
                )
            }
            Some("get_replies") => {
                let id = args["id"]
                    .as_str()
                    .ok_or("Message receipt ID is required")?;
                Ok(
                    json!({"name":"get_replies","caller":caller,"arguments":{"id":id,"again":args["again"]==true}}),
                )
            }
            _ => Err("Coordinator operation not permitted".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Grant, Instant, Value) {
        let now = Instant::now();
        let grant = Grant::issue(
            "Test coordinator",
            vec![("claude".into(), "allowed".into())],
            now,
        )
        .unwrap();
        let snapshot = json!({"settings":{"agentMessages":true},"sessions":[
            {"id":"allowed","source":"claude","title":"Test","state":"idle"},
            {"id":"other","source":"codex","title":"Private","state":"idle"}
        ]});
        (grant, now, snapshot)
    }
    #[test]
    fn pairing_status_never_contains_credential_and_malformed_records_fail_closed() {
        let mut record = PairingRecord {
            version: 1,
            name: "Test".into(),
            token: credential(),
            id: format!("external-coordinator:Test:{}", Uuid::new_v4().simple()),
            projects: vec![("claude".into(), "D:/Genting".into())],
        };
        assert!(record.validate().is_ok());
        assert!(!status(&record).to_string().contains(&record.token));
        let encoded = serde_json::to_vec(&record).unwrap();
        let decoded: PairingRecord = serde_json::from_slice(&encoded).unwrap();
        assert!(decoded.validate().is_ok());
        record.version = 99;
        assert!(record.validate().is_err());
        record.version = 1;
        record.token = "bad".into();
        assert!(record.validate().is_err());
    }

    #[test]
    fn pairing_admits_only_live_roots_in_exact_approved_source_and_project() {
        let now = Instant::now();
        let grant = Grant {
            token: credential(),
            id: "external-coordinator:Test:synthetic".into(),
            scope: Scope::Projects(vec![("claude".into(), "D:/Genting".into())]),
            expires: None,
        };
        let snapshot = json!({"settings":{"agentMessages":true},"sessions":[
            {"id":"new","source":"claude","project":"D:/Genting"},
            {"id":"old","source":"claude","project":"D:/Genting"},
            {"id":"other","source":"codex","project":"D:/Genting"},
            {"id":"prefix","source":"claude","project":"D:/Genting-other"},
            {"id":"child","source":"claude","project":"D:/Genting","parentId":"new"},
            {"id":"archived","source":"claude","project":"D:/Genting","archived":true},
            {"id":"unknown","source":"claude"}
        ]});
        let list = json!({"name":"list_sessions","token":grant.token()});
        let later = now + LEASE * 10;
        let result = grant.authorize(&list, &snapshot, later).unwrap();
        assert_eq!(result["sessions"].as_array().unwrap().len(), 2);
        for to in ["other", "prefix", "child", "archived", "unknown"] {
            let send = json!({"name":"send_message","token":grant.token(),"arguments":{
                "to":to,"text":"test","request_id":Uuid::new_v4().to_string()}});
            assert!(grant.authorize(&send, &snapshot, later).is_err());
        }
        let send = json!({"name":"send_message","token":grant.token(),"arguments":{
            "to":"new","text":"test","request_id":Uuid::new_v4().to_string()}});
        assert!(grant.authorize(&send, &snapshot, later).is_ok());
        assert!(!valid_projects(&[("claude".into(), "unassigned".into())]));
        assert!(!valid_projects(&[("claude".into(), String::new())]));
    }

    #[test]
    fn missing_expired_or_wrong_token_is_denied() {
        let (g, now, s) = fixture();
        for token in ["", "bad"] {
            assert!(g
                .authorize(&json!({"name":"list_sessions","token":token}), &s, now)
                .is_err());
        }
        assert!(g
            .authorize(
                &json!({"name":"list_sessions","token":g.token()}),
                &s,
                now + LEASE
            )
            .is_err());
    }
    #[test]
    fn new_grant_invalidates_the_old_token_and_name_is_validated() {
        let (g, now, s) = fixture();
        let targets = vec![("claude".into(), "allowed".into())];
        assert!(Grant::issue("bad]\nlabel", targets.clone(), now).is_err());
        let replacement = Grant::issue("Another coordinator", targets, now).unwrap();
        assert_ne!(g.session_id(), replacement.session_id());
        assert!(replacement
            .authorize(&json!({"name":"list_sessions","token":g.token()}), &s, now)
            .is_err());
    }
    #[test]
    fn list_only_granted_sessions() {
        let (g, now, s) = fixture();
        let result = g
            .authorize(&json!({"name":"list_sessions","token":g.token()}), &s, now)
            .unwrap();
        assert_eq!(result["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(result["sessions"][0]["id"], "allowed");
    }
    #[test]
    fn sends_are_queued_and_identity_is_server_assigned() {
        let (g, now, s) = fixture();
        let result = g
            .authorize(
                &json!({"name":"send_message","token":g.token(),
            "caller":{"client":"codex","sessionId":"forged"},
            "arguments":{"to":"allowed","text":"test","request_id":Uuid::new_v4().to_string(),
                "delivery":"steer","model":"other","reply_to":"private"}}),
                &s,
                now,
            )
            .unwrap();
        assert_eq!(result["caller"]["client"], CLIENT);
        assert_eq!(result["caller"]["sessionId"], g.session_id());
        assert_eq!(result["arguments"]["delivery"], "queue");
        assert!(result["arguments"]["model"].is_null());
        assert!(result["arguments"]["reply_to"].is_null());
    }
    #[test]
    fn refuses_out_of_scope_or_disabled_operations() {
        let (g, now, mut s) = fixture();
        for name in ["start_session", "archive_session", "call_result", "approve"] {
            assert!(g
                .authorize(&json!({"name":name,"token":g.token()}), &s, now)
                .is_err());
        }
        let req = json!({"name":"send_message","token":g.token(),"arguments":{"to":"other","text":"test","request_id":Uuid::new_v4().to_string()}});
        assert!(g.authorize(&req, &s, now).is_err());
        s["settings"]["agentMessages"] = false.into();
        assert!(g
            .authorize(&json!({"name":"list_sessions","token":g.token()}), &s, now)
            .is_err());
    }
}
