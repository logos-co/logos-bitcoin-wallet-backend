//! Who may do what: one custodian set, the host anchor always refused, unnamed methods refused.
//! There is no approver; a send is approved in the keystore's signer app.

use serde::Deserialize;

/// The wallet app's backend, which runs as a core module under this name, holds the custodian
/// role until `configure` says otherwise. The app's view reaches the wallet only through it.
pub const DEFAULT_CUSTODIAN: &str = "bitcoin_wallet_ui_backend";

/// The app's view, which holds no role. Up to 0.2.0 the app's backend ran in ui-host under this
/// name, so a roles document written then names it.
pub const APP_VIEW: &str = "bitcoin_wallet_ui";

/// Why a roles document naming the view is refused, or the name left out of a roles file, and
/// what to do about it.
pub const APP_VIEW_NAMED: &str = "bitcoin_wallet_ui is the Bitcoin wallet app's view and holds \
    no role: name the app's backend, bitcoin_wallet_ui_backend, instead. A roles.json written up \
    to 0.2.0 names the view; replace the name in it, then reload bitcoin_wallet_backend";

/// Every refusal, byte for byte; `json!` would sort the keys.
pub const NOT_AUTHORIZED: &str = r#"{"ok":false,"error":"not authorized"}"#;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    Unknown,
    HostAnchor,
    Module(String),
    Derived { parent: String, leaf: String },
    Operator(String),
}

impl Caller {
    pub fn is_module(&self, name: &str) -> bool {
        matches!(self, Caller::Module(n) if n == name)
    }

    /// Only a plainly named module has a name a request can be recorded against.
    pub fn named(&self) -> Option<&str> {
        match self {
            Caller::Module(n) if !n.is_empty() => Some(n.as_str()),
            _ => None,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Caller::Unknown => "unknown",
            Caller::HostAnchor => "host",
            Caller::Module(_) => "module",
            Caller::Derived { .. } => "derived",
            Caller::Operator(_) => "operator",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roles {
    pub custodians: Vec<String>,
}

impl Default for Roles {
    fn default() -> Self {
        Self { custodians: vec![DEFAULT_CUSTODIAN.into()] }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RoleWire {
    One(String),
    Many(Vec<String>),
}

impl Default for RoleWire {
    fn default() -> Self {
        RoleWire::Many(Vec::new())
    }
}

impl RoleWire {
    fn into_holders(self) -> Vec<String> {
        let raw = match self {
            RoleWire::One(s) => vec![s],
            RoleWire::Many(v) => v,
        };
        let mut out: Vec<String> = Vec::with_capacity(raw.len());
        for n in raw {
            let n = n.trim().to_string();
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
        out
    }
}

/// The fields `configure` takes; anything else is refused.
pub const ROLES_FIELDS: &[&str] = &["custodians"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RolesWire {
    #[serde(default)]
    custodians: RoleWire,
}

/// A roles document's custodians: trimmed, deduplicated, blanks dropped.
fn holders(doc: &str) -> Result<Vec<String>, String> {
    let v: serde_json::Value = serde_json::from_str(doc).map_err(|e| format!("bad roles document: {e}"))?;
    if !v.is_object() {
        return Err("roles document must be an object".into());
    }
    let wire: RolesWire = serde_json::from_value(v).map_err(|e| format!("bad roles document: {e}"))?;
    Ok(wire.custodians.into_holders())
}

impl Roles {
    /// Replaces the custodian set. Total, not a patch: `{}` leaves nobody holding it. A
    /// malformed document, an unknown key or the app's view is refused and the roles in force stay.
    pub fn configure(&mut self, doc: &str) -> Result<(), String> {
        let custodians = holders(doc)?;
        if custodians.iter().any(|n| n == APP_VIEW) {
            return Err(APP_VIEW_NAMED.into());
        }
        self.custodians = custodians;
        Ok(())
    }

    /// Roles at load: no file means the defaults; an unreadable one means nobody. The app's view
    /// is left out, with the note to log.
    pub fn from_file(contents: Option<&str>) -> (Self, Option<&'static str>) {
        let Some(text) = contents else { return (Self::default(), None) };
        match holders(text) {
            Err(_) => (Self { custodians: vec![] }, None),
            Ok(mut custodians) => {
                let named = custodians.iter().any(|n| n == APP_VIEW);
                custodians.retain(|n| n != APP_VIEW);
                (Self { custodians }, named.then_some(APP_VIEW_NAMED))
            }
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({"custodians": self.custodians})
    }

    pub fn holds(&self, caller: &Caller) -> bool {
        self.custodians.iter().any(|h| !h.is_empty() && caller.is_module(h))
    }
}

/// Custodian only: the roles, the network, opening and closing, the public descriptors, the
/// wallet's birthday and gap limit, its receive addresses and their labels (personal notes), the
/// device-wide source settings, and rebroadcasting.
pub const CUSTODIAN_METHODS: &[&str] = &[
    "configure",
    "set_active_network",
    "open_wallet",
    "close_wallet",
    "descriptors",
    "set_gap_limit",
    "receive_addresses",
    "set_address_label",
    "set_sources",
    "set_source",
    "set_proxy",
    "set_tor_use",
    "set_local_sends",
    "clear_suspect",
    "rebroadcast",
    "abandon_send",
    "set_birthday",
    "set_own_peers",
    "peer_list",
];

/// Any named module may ask for a send; the person approves it in the signer app.
pub const REQUESTER_METHODS: &[&str] = &["request_send", "request_fee_bump"];

/// The requester of that send, or a custodian.
pub const CANCEL_METHODS: &[&str] = &["cancel_send"];

/// Reads and passthroughs that need no role.
pub const UNGATED_METHODS: &[&str] = &[
    "caller_identity",
    "list_networks",
    "list_wallets",
    "job_status",
    "wallet_status",
    "balances",
    "history",
    "receive_address",
    "current_address",
    "fee_rates",
    "address_valid",
    "format_btc",
    "parse_btc",
    "sources",
    "source_health",
    "probe",
    "exposure",
    "send_status",
    "list_sends",
];

pub fn custodian_admits(method: &str, roles: &Roles, caller: &Caller) -> bool {
    CUSTODIAN_METHODS.contains(&method) && roles.holds(caller)
}

/// Asking for a send: any named module, never the host anchor.
pub fn requester_admits(method: &str, caller: &Caller) -> bool {
    REQUESTER_METHODS.contains(&method) && caller.named().is_some()
}

/// Withdrawing a send: the module that asked for it, or a custodian.
pub fn canceller_admits(roles: &Roles, caller: &Caller, requester: &str) -> bool {
    roles.holds(caller) || (!requester.is_empty() && caller.named() == Some(requester))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(n: &str) -> Caller {
        Caller::Module(n.into())
    }

    #[test]
    fn defaults_admit_the_app_only() {
        let r = Roles::default();
        assert!(custodian_admits("open_wallet", &r, &m("bitcoin_wallet_ui_backend")));
        assert!(!custodian_admits("open_wallet", &r, &m("bitcoin_wallet_cli")));
        assert!(!custodian_admits("configure", &r, &m("some_dapp")));
    }

    // The app's backend, not its view: the view has no business calling the wallet directly.
    #[test]
    fn the_app_backend_not_its_view() {
        let r = Roles::default();
        assert!(custodian_admits("open_wallet", &r, &m("bitcoin_wallet_ui_backend")));
        for who in [m("bitcoin_wallet_ui"), m("bitcoin_wallet_ui_backend_x"), m("bitcoin_wallet_ui_backends")] {
            assert!(!custodian_admits("open_wallet", &r, &who), "{who:?}");
        }
    }

    #[test]
    fn configure_is_total_and_refuses_unknown_keys() {
        let mut r = Roles::default();
        assert!(r.configure(r#"{"custodian":"x"}"#).is_err(), "the singular spelling is refused");
        assert!(r.configure(r#"{"approvers":["x"]}"#).is_err(), "there is no approver role here");
        assert!(r.configure("[]").is_err());
        assert!(r.configure("{").is_err());
        assert_eq!(r, Roles::default(), "a refused document leaves the roles in force");
        r.configure(r#"{"custodians":"bitcoin_wallet_cli"}"#).unwrap();
        assert_eq!(r.custodians, vec!["bitcoin_wallet_cli".to_string()]);
        assert!(!custodian_admits("open_wallet", &r, &m("bitcoin_wallet_ui_backend")), "the app was not restated");
        r.configure(r#"{"custodians":[" a ","a","",  "b"]}"#).unwrap();
        assert_eq!(r.custodians, vec!["a".to_string(), "b".to_string()], "trimmed, deduplicated, blanks dropped");
        r.configure("{}").unwrap();
        assert!(r.custodians.is_empty(), "an empty document is nobody");
        assert!(!custodian_admits("open_wallet", &r, &m("bitcoin_wallet_ui_backend")));
    }

    #[test]
    fn the_host_anchor_and_strangers_are_refused_everywhere() {
        let mut r = Roles::default();
        r.configure(r#"{"custodians":["bitcoin_wallet_ui_backend","core","capability_module",""]}"#).unwrap();
        let strangers = [
            Caller::HostAnchor,
            Caller::Unknown,
            Caller::Derived { parent: "bitcoin_wallet_ui_backend".into(), leaf: "x".into() },
            Caller::Operator("bitcoin_wallet_ui_backend".into()),
            m(""),
        ];
        for who in &strangers {
            for method in CUSTODIAN_METHODS {
                assert!(!custodian_admits(method, &r, who), "{method} {who:?}");
            }
            for method in REQUESTER_METHODS {
                assert!(!requester_admits(method, who), "{method} {who:?}");
            }
            assert!(!canceller_admits(&r, who, "bitcoin_wallet_ui_backend"), "{who:?}");
        }
        assert!(requester_admits("request_send", &m("some_dapp")));
        assert!(!requester_admits("open_wallet", &m("some_dapp")), "a request method only");
    }

    #[test]
    fn a_method_the_registry_does_not_name_is_refused_even_for_the_holder() {
        let r = Roles::default();
        assert!(!custodian_admits("balances", &r, &m("bitcoin_wallet_ui_backend")));
        assert!(!custodian_admits("open_walet", &r, &m("bitcoin_wallet_ui_backend")), "a typo fails closed");
        assert!(!custodian_admits("approve_send", &r, &m("bitcoin_wallet_ui_backend")), "approval is the signer app's");
    }

    #[test]
    fn the_requester_or_a_custodian_may_cancel() {
        let r = Roles::default();
        assert!(canceller_admits(&r, &m("some_dapp"), "some_dapp"));
        assert!(canceller_admits(&r, &m("bitcoin_wallet_ui_backend"), "some_dapp"));
        assert!(!canceller_admits(&r, &m("other_dapp"), "some_dapp"));
        assert!(!canceller_admits(&r, &m("other_dapp"), ""), "a send with no requester is the custodian's");
    }

    #[test]
    fn the_registries_do_not_overlap() {
        let all = [CUSTODIAN_METHODS, REQUESTER_METHODS, CANCEL_METHODS, UNGATED_METHODS];
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                for x in a.iter() {
                    assert!(!b.contains(x), "{x} is in two registries");
                }
            }
        }
    }

    // 0.2.0's documented enrolment names the view: refused, saying what to name instead.
    #[test]
    fn configure_refuses_the_app_s_view() {
        let mut r = Roles::default();
        for doc in [r#"{"custodians":["bitcoin_wallet_ui","bitcoin_wallet_cli"]}"#, r#"{"custodians":" bitcoin_wallet_ui "}"#] {
            assert_eq!(r.configure(doc), Err(APP_VIEW_NAMED.to_string()), "{doc}");
            assert_eq!(r, Roles::default(), "the roles in force stay");
        }
    }

    // A roles file from 0.2.0 names the view, not the backend: the view is left out and the note
    // logged, so nothing holds a role under the view's name and the log says what to change.
    #[test]
    fn a_roles_file_naming_the_view_leaves_it_out() {
        let (r, note) = Roles::from_file(Some(r#"{"custodians":["bitcoin_wallet_ui","bitcoin_wallet_cli"]}"#));
        assert_eq!(r.custodians, vec!["bitcoin_wallet_cli".to_string()]);
        assert_eq!(note, Some(APP_VIEW_NAMED));
        assert!(!custodian_admits("configure", &r, &m("bitcoin_wallet_ui")));
        assert!(!custodian_admits("configure", &r, &m("bitcoin_wallet_ui_backend")), "not translated");
        let (r, note) = Roles::from_file(Some(r#"{"custodians":["bitcoin_wallet_ui_backend","bitcoin_wallet_cli"]}"#));
        assert_eq!(r.custodians.len(), 2);
        assert_eq!(note, None);
    }

    #[test]
    fn roles_file() {
        let custodians = |text: Option<&str>| Roles::from_file(text).0.custodians;
        assert_eq!(Roles::from_file(None), (Roles::default(), None));
        assert_eq!(custodians(Some(r#"{"custodians":["a"]}"#)), vec!["a".to_string()]);
        assert!(custodians(Some("{")).is_empty(), "a torn file admits nobody");
        assert!(custodians(Some(r#"{"custodians":["a"],"x":1}"#)).is_empty());
    }

    #[test]
    fn refusal_is_exact() {
        let v: serde_json::Value = serde_json::from_str(NOT_AUTHORIZED).unwrap();
        assert_eq!(v, serde_json::json!({"ok": false, "error": "not authorized"}));
        assert!(NOT_AUTHORIZED.starts_with(r#"{"ok":false,"#));
    }
}
