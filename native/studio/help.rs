//! Help & Support (`/help`) page with repository link and Donate wallet addresses.
use super::{
    Html, Result, Studio,
    shell::{external, frame, icon},
};
use maud::html;

pub const REPO_URL: &str = "https://github.com/KiaroSama/Numera-Gen-MCP";

const WALLETS: [(&str, &str, &str); 8] = [
    (
        "Bitcoin",
        "BTC",
        "bc1qmth5m03pu5hujw5xw5jmywam3jj3sqwqupesdt",
    ),
    (
        "BEP20",
        "USDT / BNB / USDC",
        "0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef",
    ),
    (
        "TRC20",
        "USDT / TRX / USDC",
        "TWBA3xFTqgZAeAYMxqo85xWnzvty3DcAhw",
    ),
    ("ERC20", "ETH", "0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef"),
    (
        "TON",
        "TON",
        "UQCN8Umo_OfOWqImZetQsrNStPcmLkMAKajFyiCOhso23NDb",
    ),
    ("LTC", "LTC", "ltc1qntqnnrunadurnw4cshv3qgspywrueyyeyngwuy"),
    (
        "Solana",
        "SOL",
        "7B2wkczUjmkDhETwQuknBL8sUsbuV7nErxc317TmQuwR",
    ),
    (
        "Polygon",
        "POL",
        "0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef",
    ),
];

impl Studio {
    pub(super) async fn help_page(&self) -> Result<Html> {
        let log_dir = self
            .app
            .current()
            .ok()
            .and_then(|s| {
                s.config.value["logging"]["directory"]
                    .as_str()
                    .map(str::to_owned)
            })
            .map(|p| crate::files::output::strip_windows_unc(&p))
            .unwrap_or_default();

        Ok(frame(
            "help",
            "Help & Support",
            html! {
                section.sheet {
                    div.between {
                        div {
                            h2 { "Numera Gen MCP" }
                            p.hint { "Version " (crate::build_identity::VERSION) " · Native Rust media router and Studio" }
                        }
                        div.actions {
                            (external(REPO_URL, "Open GitHub Repository"))
                            (external(&format!("{REPO_URL}/releases"), "Releases"))
                            (external(&format!("{REPO_URL}/issues"), "Report an issue"))
                        }
                    }
                    p {
                        "Source code, setup guides, release checksums, and issue tracking live on GitHub at "
                        a.out.help-repo-link href=(REPO_URL) target="_blank" rel="noreferrer noopener" { (REPO_URL) (icon("external")) }
                        "."
                    }
                }

                section.sheet id="donate" {
                    h2 { "Donate & support development" }
                    p.hint { "If Numera Gen MCP saves you time, you can support ongoing development using any network below. Double-check the network before sending." }
                    div.wallet-list {
                        @for (network, asset, address) in WALLETS {
                            div.wallet-row {
                                div.wallet-meta {
                                    strong { (network) }
                                    small { (asset) }
                                }
                                code.wallet-addr { (address) }
                                button.btn.small.ghost.copy-btn type="button" data-copy=(address) aria-label=(format!("Copy {network} address")) {
                                    (icon("copy"))
                                    span { "Copy" }
                                }
                            }
                        }
                    }
                }

                section.sheet {
                    h2 { "Quick diagnostics" }
                    dl.facts {
                        dt { "Check readiness" }
                        dd.path-row {
                            code.path-text { "Numera-Gen readiness" }
                            button.btn.small.ghost.copy-btn type="button" data-copy="Numera-Gen readiness" { "Copy" }
                        }
                        dt { "Optional Google Flow CLI" }
                        dd.path-row {
                            code.path-text { "Numera-Gen gflow status" }
                            button.btn.small.ghost.copy-btn type="button" data-copy="Numera-Gen gflow status" { "Copy" }
                        }
                        @if !log_dir.is_empty() {
                            dt { "Log folder" }
                            dd.path-row {
                                code.path-text { (log_dir) }
                                button.btn.small.ghost.copy-btn type="button" data-copy=(log_dir) { "Copy" }
                            }
                        }
                    }
                    div.actions {
                        a.btn.small href=(format!("{}jobs?tab=logs", super::current_base())) { "View runtime logs" }
                        a.btn.small href=(format!("{}tools", super::current_base())) { "Open MCP tool explorer" }
                    }
                }
            },
        ))
    }
}

/// Optional `ffroliva/gflow-cli` management panel shown on `/providers/flow`.
pub(super) fn gflow_panel(
    check_sec: &Html,
    install_sec: &Html,
    update_sec: &Html,
    action_url: &str,
    st: &crate::services::gflow::Status,
) -> Html {
    let ver = st.version.as_deref().unwrap_or("Not installed");
    let auth_tag = if st.authenticated { "ok" } else { "warn" };
    let auth_txt = if st.authenticated {
        "Signed in"
    } else {
        "Sign-in needed"
    };
    html! {
        section.sheet {
            div.between {
                div {
                    h2 { "Optional Google Flow CLI (gflow-cli)" }
                    p.hint { "Powered by ffroliva/gflow-cli (MIT submodule at integrations/gflow-cli). Install only if you use Google Flow." }
                }
                span class=(format!("tag {auth_tag}")) { (auth_txt) }
            }
            dl.facts {
                dt { "Installed version" } dd.mono { (ver) }
                @if let Some(latest) = &st.latest_version {
                    dt { "Latest release" } dd.mono { "v" (latest) }
                    dt { "Update status" }
                    dd {
                        @if st.update_available {
                            span.tag.warn { "Update available" }
                        } @else if st.installed {
                            span.tag.ok { "Up to date" }
                        } @else {
                            "Not installed (optional)"
                        }
                    }
                }
                dt { "Submodule present" } dd { (if st.submodule_present { "Yes (integrations/gflow-cli)" } else { "Not checked out" }) }
                dt { "uv available" } dd { (if st.uv_available { "Yes" } else { "Missing — install uv to manage gflow-cli" }) }
                dt { "Auth status" } dd { (st.auth_detail) }
                @if let Some(credits) = &st.credits {
                    dt { "Flow credits" } dd.mono { (credits) }
                }
                dt { "Sign-in command" }
                dd.path-row {
                    code.path-text { (crate::services::gflow::login_command()) }
                    button.btn.small.ghost.copy-btn type="button" data-copy=(crate::services::gflow::login_command()) { "Copy" }
                }
            }
            div.actions {
                form method="post" action=(action_url) data-busy-label="Checking…" {
                    (check_sec)
                    button.btn.small type="submit" { "Check status & latest release" }
                }
                @if !st.installed {
                    form method="post" action=(action_url) data-busy-label="Installing…" {
                        (install_sec)
                        button.btn.small.primary type="submit" { "Install gflow-cli (optional)" }
                    }
                } @else {
                    form method="post" action=(action_url) data-busy-label="Updating…" {
                        (update_sec)
                        button.btn.small.primary type="submit" { "Update to latest release" }
                    }
                }
                (external(crate::services::gflow::REPO_URL, "gflow-cli on GitHub"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::gflow::Status;

    #[test]
    fn gflow_panel_renders_uninstalled_and_authenticated_states() {
        let sec = maud::html! { input type="hidden" name="action" value="gflow_check"; };
        let uninstalled = Status {
            installed: false,
            binary_path: None,
            version: None,
            latest_version: None,
            update_available: false,
            authenticated: false,
            auth_detail: "Not installed.".into(),
            credits: None,
            submodule_present: false,
            uv_available: false,
        };
        let a = gflow_panel(&sec, &sec, &sec, "action", &uninstalled).into_string();
        assert!(a.contains("Install gflow-cli (optional)"));
        assert!(a.contains("Sign-in needed"));
        assert!(a.contains("Not checked out"));
        assert!(a.contains("Missing — install uv"));
        assert!(!a.contains("Flow credits"));

        let installed = Status {
            installed: true,
            binary_path: Some("gflow".into()),
            version: Some("0.123.0".into()),
            latest_version: Some("0.124.0".into()),
            update_available: true,
            authenticated: true,
            auth_detail: "Authenticated".into(),
            credits: Some("420".into()),
            submodule_present: true,
            uv_available: true,
        };
        let b = gflow_panel(&sec, &sec, &sec, "action", &installed).into_string();
        assert!(b.contains("Update to latest release"));
        assert!(b.contains("Signed in"));
        assert!(b.contains("Yes (integrations/gflow-cli)"));
        assert!(b.contains("Flow credits"));
        assert!(b.contains("420"));
    }
}
