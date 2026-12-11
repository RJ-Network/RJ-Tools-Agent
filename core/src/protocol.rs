//! What an agent sends and gets back, whatever carried it. A transport only moves one line each way and
//! says where the line came from; today the only one is the local named pipe in the app. Foundation for a
//! later network transport: it is refused here until access keys exist, so adding a listener alone gives
//! no access. See docs/tahap4.md.

use crate::gate::{Denial, Gate, Host, Reason};
use serde_json::{json, Value};

/// Where a request came from. Set by the transport, never read from the request.
pub enum Source {
    /// A program of the same Windows user: the pipe accepts no other user and no remote client.
    LocalPipe,
    /// The built-in agent inside the app. Only the app itself sets this source.
    InApp,
    /// Not built. A network request will have to carry an access key that the app checks.
    Network { access_key: Option<String> },
}

/// May requests from this source reach the gate at all?
pub fn admit(source: &Source) -> Result<(), Denial> {
    match source {
        Source::LocalPipe | Source::InApp => Ok(()),
        // No key can be valid before there is a way to issue one.
        Source::Network { .. } => Err(Denial { reason: Reason::NoPermission, message: "Akses lewat jaringan belum dibuat.".into() }),
    }
}

/// The reply a caller gets.
pub fn reply(result: Result<Value, Denial>) -> Value {
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(denial) => json!({ "denied": denial.reason.code(), "message": denial.message }),
    }
}

/// One request line `{agent, tool, panel, args}` to one reply. The parse error never repeats the input,
/// which may hold a password.
pub fn serve(gate: &Gate, host: &dyn Host, source: &Source, line: &str) -> Value {
    if let Err(denial) = admit(source) {
        return reply(Err(denial));
    }
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return json!({ "denied": Reason::BadArgs.code(), "message": "Permintaan bukan JSON." });
    };
    let text = |key: &str| request[key].as_str().unwrap_or("");
    // The built-in agent's name belongs to the app: from outside it would pass for it in the log and report its tasks.
    if !matches!(source, Source::InApp) && text("agent") == crate::agent_llm::AGENT {
        return reply(Err(Denial { reason: Reason::BadArgs, message: format!("Nama agent \"{}\" dipakai agent bawaan aplikasi. Pakai nama lain di --agent.", crate::agent_llm::AGENT) }));
    }
    reply(gate.call(host, text("agent"), text("tool"), request["panel"].as_str(), &request["args"]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_app_is_admitted_network_is_not() {
        assert!(admit(&Source::InApp).is_ok());
        assert!(admit(&Source::Network { access_key: None }).is_err());
    }
}
