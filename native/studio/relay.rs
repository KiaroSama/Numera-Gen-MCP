//! Studio UI pages and form handlers for Cloudflare Workers proxy relay.
use super::{
    Form, Html, Result, Studio, invalid,
    shell::{frame, hidden, icon, select, tag},
};
use crate::{
    config::{self, managed},
    devtools::private_files::Secret,
    router::cloudflare_relay as relay,
};
use maud::html;

impl Studio {
    pub(super) fn relay_page(&self, q: &Form) -> Result<Html> {
        let snapshot = self.app.current()?;
        let is_managed = managed::is_managed(&snapshot.config, &snapshot.runtime.root);
        let connections = snapshot.config.value["connections"]
            .as_object()
            .ok_or_else(|| invalid("No configured connections available."))?;
        let names: Vec<&str> = connections
            .keys()
            .filter_map(|k| k.checked_str().ok())
            .collect();
        let selected = q
            .opt("connection")
            .or_else(|| names.first().copied())
            .unwrap_or("");
        Ok(frame(
            "relay",
            "Proxy & Relay",
            html! {
                div.relay-hero {
                    (super::icons::badge("cloudflare", "lg", "Cloudflare"))
                    div {
                        h2 { "Cloudflare Workers Relay" }
                        p.lead{"Deploy a protected Cloudflare Worker relay or attach an existing workers.dev or custom domain endpoint to any connection."}
                    }
                }
                @if !is_managed {
                    p.warnbox{"This session uses an external profile. Start Studio with the managed router to deploy or change Cloudflare Relays."}
                } @else if names.is_empty() {
                    section.blank{(icon("connections")) h2{"Add a connection first"}
                        p{"Cloudflare Relay attaches to an existing connection."}
                        a.btn.primary href="setup"{"Add connection"}
                    }
                } @else {
                    section.sheet{
                        h2{"Auto-deploy Worker with Cloudflare API token"}
                        p.hint{"Your Cloudflare API token is used only for this deployment call. It is never saved or logged; only the generated random relay auth secret is stored encrypted."}
                        form method="post" action="action" enctype="multipart/form-data" autocomplete="off"{
                            (self.security("relay_deploy"))
                            (select("connection", "Target connection", &names, selected, ""))
                            label{"Cloudflare Account ID" input name="account_id" required maxlength="64" pattern="[a-zA-Z0-9_-]+" placeholder="32-char account ID";}
                            label{"Worker name" input name="worker_name" required maxlength="63" value=(relay::DEFAULT_WORKER_NAME) pattern="[a-z0-9][a-z0-9-]*[a-z0-9]|[a-z0-9]";}
                            label{"Custom domain (optional, replaces workers.dev)" input name="custom_domain" maxlength="253" placeholder="relay.example.com";}
                            label{"Cloudflare Zone ID (optional, auto-detected from domain)" input name="zone_id" maxlength="64" pattern="[a-zA-Z0-9_-]*";}
                            label{"Cloudflare API Token (Workers Scripts Edit; Zone Read if auto-detecting zone)" input type="password" name="key" required autocomplete="new-password" maxlength="8192";}
                            div.actions{button.primary type="submit"{"Deploy and attach relay"(icon("next"))} a.btn href="connections"{"Back to connections"}}
                        }
                    }
                    section.sheet{
                        h2{"Connect an existing Cloudflare Relay"}
                        form method="post" action="action" enctype="multipart/form-data" autocomplete="off"{
                            (self.security("relay_connect"))
                            (select("connection", "Target connection", &names, selected, ""))
                            label{"Relay URL or custom domain" input type="text" name="relay_url" required maxlength="512" placeholder="https://relay.example.com or relay.example.com";}
                            label{"Relay auth secret (x-relay-auth)" input type="password" name="key" required autocomplete="new-password" maxlength="8192";}
                            div.actions{button.primary type="submit"{"Save and test relay"(icon("check"))}}
                        }
                    }
                    section.sheet{
                        h2{"Configured relays"}
                        @for (name, conn) in connections {
                            @let is_relay = conn["proxy"]["type"].as_str() == Some("cloudflare-relay");
                            @let conn_name = name.checked_str().unwrap_or("");
                            @let current_url = conn["proxy"]["url"].as_str().unwrap_or("");
                            @if is_relay && !conn_name.is_empty() {
                                div.between{
                                    div.modelhead{
                                        (super::icons::badge("cloudflare", "md", "Cloudflare"))
                                        div{strong{(conn_name)} p{code{(current_url)}}}
                                    }
                                    div.actions{
                                        (tag("cloudflare-relay"))
                                        form method="post" action="action"{
                                            (self.security("relay_update_url"))
                                            (hidden("connection", conn_name))
                                            input type="text" name="relay_url" required maxlength="512" value=(current_url) placeholder="relay.example.com";
                                            button.small type="submit"{"Change domain"}
                                        }
                                        form method="post" action="action"{
                                            (self.security("relay_check"))
                                            (hidden("connection", conn_name))
                                            button.small type="submit"{"Test relay"}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        ))
    }

    pub(super) async fn relay_deploy(&self, form: Form) -> Result<Html> {
        self.relay_deploy_with_base(form, relay::CLOUDFLARE_API_BASE)
            .await
    }

    async fn relay_deploy_with_base(&self, mut form: Form, api_base: &str) -> Result<Html> {
        let connection = form.required("connection")?.to_owned();
        let account_id = form.required("account_id")?.to_owned();
        let worker_name = form
            .opt("worker_name")
            .unwrap_or(relay::DEFAULT_WORKER_NAME)
            .to_owned();
        let custom_domain = form.opt("custom_domain").map(str::to_owned);
        let zone_id = form.opt("zone_id").map(str::to_owned);
        let secret = form
            .secret
            .take()
            .ok_or_else(|| invalid("Enter your Cloudflare API token."))?;
        let token = std::str::from_utf8(&secret.0)
            .map_err(|_| invalid("Cloudflare API token must be UTF-8."))?
            .to_owned();
        drop(secret);
        let deployed = relay::deploy_worker_with_domain(
            api_base,
            &account_id,
            &token,
            &worker_name,
            custom_domain.as_deref(),
            zone_id.as_deref(),
        )
        .await?;
        drop(token);
        let relay_auth_probe = String::from_utf8(deployed.relay_auth.0.clone())
            .map_err(|_| invalid("Generated relay secret is invalid."))?;
        let snapshot = self.app.current()?;
        relay::save_relay_for_connection(
            &snapshot.runtime.root,
            &connection,
            &deployed.relay_url,
            deployed.relay_auth,
        )?;
        let health = relay::check_relay(&deployed.relay_url, &relay_auth_probe).await?;
        Ok(self.relay_result(&connection, &deployed.relay_url, &health, true))
    }

    pub(super) async fn relay_connect(&self, mut form: Form) -> Result<Html> {
        let connection = form.required("connection")?.to_owned();
        let relay_url = relay::normalize_relay_endpoint(form.required("relay_url")?)?;
        let secret: Secret = form
            .secret
            .take()
            .ok_or_else(|| invalid("Enter the relay auth secret."))?;
        let probe_secret = std::str::from_utf8(&secret.0)
            .map_err(|_| invalid("Relay auth secret must be UTF-8."))?
            .to_owned();
        let snapshot = self.app.current()?;
        relay::save_relay_for_connection(&snapshot.runtime.root, &connection, &relay_url, secret)?;
        let health = relay::check_relay(&relay_url, &probe_secret).await?;
        Ok(self.relay_result(&connection, &relay_url, &health, false))
    }

    pub(super) async fn relay_update_url(&self, form: Form) -> Result<Html> {
        let connection = form.required("connection")?.to_owned();
        let new_endpoint = form.required("relay_url")?.to_owned();
        let snapshot = self.app.current()?;
        let saved = relay::update_relay_url_for_connection(
            &snapshot.runtime.root,
            &connection,
            &new_endpoint,
        )?;
        let relay_url = saved["relay_url"]
            .as_str()
            .ok_or_else(|| invalid("Updated relay URL is missing."))?
            .to_owned();
        let (_, conn) = snapshot.config.select(Some(&connection))?;
        let auth = config::resolve_proxy_auth(&conn, &snapshot.env)?
            .ok_or_else(|| invalid("Cloudflare Relay auth secret is missing."))?;
        let health = relay::check_relay(&relay_url, &auth).await?;
        Ok(self.relay_result(&connection, &relay_url, &health, false))
    }

    pub(super) async fn relay_check(&self, form: Form) -> Result<Html> {
        let connection = form.required("connection")?.to_owned();
        let snapshot = self.app.current()?;
        let (_, conn) = snapshot.config.select(Some(&connection))?;
        if conn["proxy"]["type"].as_str() != Some("cloudflare-relay") {
            return Err(invalid("This connection does not use a Cloudflare Relay."));
        }
        let relay_url = conn["proxy"]["url"]
            .as_str()
            .ok_or_else(|| invalid("Cloudflare Relay URL is missing."))?
            .to_owned();
        let auth = config::resolve_proxy_auth(&conn, &snapshot.env)?
            .ok_or_else(|| invalid("Cloudflare Relay auth secret is missing."))?;
        let health = relay::check_relay(&relay_url, &auth).await?;
        Ok(self.relay_result(&connection, &relay_url, &health, false))
    }

    fn relay_result(
        &self,
        connection: &str,
        relay_url: &str,
        health: &relay::RelayHealth,
        deployed: bool,
    ) -> Html {
        let title = if deployed {
            "Cloudflare Relay deployed"
        } else {
            "Cloudflare Relay status"
        };
        let status_label = health.status.as_str();
        frame(
            "connections",
            title,
            html! {
                section.sheet{
                    div.between{h2{(connection)} (tag(status_label))}
                    dl.facts{
                        dt{"Relay URL"} dd{code{(relay_url)}}
                        dt{"Probe"} dd{(health.detail)}
                        @if let Some(code) = health.http_status { dt{"HTTP status"} dd{(code)} }
                    }
                    div.actions{
                        a.btn.primary href="relay"{"Manage relays"}
                        a.btn href="connections"{"Back to connections"}
                    }
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::ConfigReload, logging::Logger, mcp::application::Application,
        runtime_paths::RuntimePaths,
    };
    use serde_json::json;
    use std::{collections::HashMap, fs, path::PathBuf, sync::Arc};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use tokio_util::sync::CancellationToken;
    use uuid::Uuid;

    struct Work(PathBuf);
    impl Work {
        fn new(label: &str) -> Self {
            let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(".ci-work")
                .join("cf-relay-tmp")
                .join(format!("studio-{label}-{}", Uuid::new_v4()));
            fs::create_dir_all(&p).unwrap();
            Self(fs::canonicalize(p).unwrap())
        }
    }
    impl Drop for Work {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make_studio(root: &std::path::Path, connections: serde_json::Value) -> Studio {
        let rt = RuntimePaths::new(root).unwrap();
        let file = managed::initialize(root).unwrap();
        let mut raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        raw["connections"] = connections;
        fs::write(&file, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
        let env = HashMap::new();
        let cfg = config::load_config(&[], &env, root).unwrap();
        let reload = ConfigReload::new(cfg.clone(), file, vec![], env.clone());
        let app = Application::new(
            cfg,
            Some(reload),
            Arc::new(Logger::new(&root.join("logs"), "ERROR")),
            rt,
            env,
            CancellationToken::new(),
        )
        .unwrap();
        Studio::new(Arc::new(app), 22500).unwrap()
    }

    fn demo_conn() -> serde_json::Value {
        json!({
            "demo": {
                "adapter": "openai-images",
                "baseUrl": "https://api.openai.com/v1",
                "auth": {"type": "bearer", "origin": "https://api.openai.com", "secretEnv": "TEST_API_KEY"},
                "defaultModel": "gpt-image-2",
                "configuredModels": [{"id": "gpt-image-2", "name": "GPT Image 2"}]
            }
        })
    }

    async fn read_req(sock: &mut tokio::net::TcpStream) -> (String, String, Option<String>) {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        loop {
            let n = sock.read(&mut tmp).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                let cl = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                if buf.len() >= pos + 4 + cl {
                    let mut lines = head.lines();
                    let first = lines.next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("").to_owned();
                    let path = parts.next().unwrap_or("").to_owned();
                    let challenge = lines.find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case(relay::CHECK_HEADER)
                            .then(|| v.trim().to_owned())
                    });
                    return (method, path, challenge);
                }
            }
        }
        (String::new(), String::new(), None)
    }

    #[tokio::test]
    async fn studio_relay_pages_and_actions_cover_branches() {
        let empty = Work::new("empty");
        let studio_empty = make_studio(&empty.0, json!({}));
        let html_empty = studio_empty
            .relay_page(&Form::default())
            .unwrap()
            .into_string();
        assert!(html_empty.contains("Add a connection first"));

        let w = Work::new("full");
        let studio = make_studio(&w.0, demo_conn());
        let html = studio.relay_page(&Form::default()).unwrap().into_string();
        assert!(html.contains("Auto-deploy Worker"));

        // Missing token / non-UTF8 token on relay_deploy
        let mut bad_form = Form::default();
        bad_form.fields.insert("connection".into(), "demo".into());
        bad_form
            .fields
            .insert("account_id".into(), "acct123456".into());
        assert!(
            studio
                .relay_deploy_with_base(bad_form, "http://127.0.0.1:9")
                .await
                .is_err()
        );

        let mut non_utf8 = Form::default();
        non_utf8.fields.insert("connection".into(), "demo".into());
        non_utf8
            .fields
            .insert("account_id".into(), "acct123456".into());
        non_utf8.secret = Some(Secret(vec![0xff, 0xfe]));
        assert!(
            studio
                .relay_deploy_with_base(non_utf8, "http://127.0.0.1:9")
                .await
                .is_err()
        );

        // relay_check rejects non-relay connection
        let mut chk = Form::default();
        chk.fields.insert("connection".into(), "demo".into());
        assert!(studio.relay_check(chk).await.is_err());

        // relay_connect missing secret / invalid UTF-8
        let mut conn_miss = Form::default();
        conn_miss.fields.insert("connection".into(), "demo".into());
        conn_miss
            .fields
            .insert("relay_url".into(), "http://127.0.0.1:9".into());
        assert!(studio.relay_connect(conn_miss).await.is_err());

        // Mock relay server for connect & check
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let probe_url = format!("http://{}", probe.local_addr().unwrap());
        let probe_task = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut s, _) = probe.accept().await.unwrap();
                let (_, _, ch) = read_req(&mut s).await;
                let h = ch.unwrap_or_default();
                let resp = format!(
                    "HTTP/1.1 204 No Content\r\n{}: {h}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                    relay::CHECK_HEADER
                );
                s.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        let mut cf = Form::default();
        cf.fields.insert("connection".into(), "demo".into());
        cf.fields.insert("relay_url".into(), probe_url.clone());
        cf.secret = Some(Secret(b"my-relay-secret".to_vec()));
        let connected = studio.relay_connect(cf).await.unwrap().into_string();
        assert!(connected.contains("Accepted"));

        // Relay page now renders configured relay entry
        let listed = studio.relay_page(&Form::default()).unwrap().into_string();
        assert!(listed.contains(&probe_url));

        let mut chk_ok = Form::default();
        chk_ok.fields.insert("connection".into(), "demo".into());
        let checked = studio.relay_check(chk_ok).await.unwrap().into_string();
        assert!(checked.contains("Accepted"));
        probe_task.await.unwrap();

        // Update domain preserves stored secret and probes new endpoint
        let mut upd_bad = Form::default();
        upd_bad.fields.insert("connection".into(), "demo".into());
        upd_bad
            .fields
            .insert("relay_url".into(), "http://bad.example.com".into());
        assert!(studio.relay_update_url(upd_bad).await.is_err());

        let probe2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let probe2_url = format!("http://{}", probe2.local_addr().unwrap());
        let probe2_task = tokio::spawn(async move {
            let (mut s, _) = probe2.accept().await.unwrap();
            let (_, _, ch) = read_req(&mut s).await;
            let h = ch.unwrap_or_default();
            let resp = format!(
                "HTTP/1.1 204 No Content\r\n{}: {h}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                relay::CHECK_HEADER
            );
            s.write_all(resp.as_bytes()).await.unwrap();
        });
        let mut upd_ok = Form::default();
        upd_ok.fields.insert("connection".into(), "demo".into());
        upd_ok.fields.insert("relay_url".into(), probe2_url.clone());
        let updated = studio.relay_update_url(upd_ok).await.unwrap().into_string();
        assert!(updated.contains("Accepted"));
        assert!(updated.contains(&probe2_url));
        probe2_task.await.unwrap();

        // Mock Cloudflare API for relay_deploy_with_base
        let cf_api = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cf_base = format!("http://{}", cf_api.local_addr().unwrap());
        let cf_task = tokio::spawn(async move {
            for _ in 0..3 {
                let (mut s, _) = cf_api.accept().await.unwrap();
                let (m, p, _) = read_req(&mut s).await;
                let body = if m == "GET" && p.ends_with("/subdomain") {
                    r#"{"success":true,"result":{"subdomain":"team-x"}}"#
                } else {
                    r#"{"success":true}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                s.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        let mut dep = Form::default();
        dep.fields.insert("connection".into(), "demo".into());
        dep.fields.insert("account_id".into(), "acct123456".into());
        dep.fields.insert("worker_name".into(), "my-relay".into());
        dep.secret = Some(Secret(b"cf-api-token-test".to_vec()));
        let dep_html = studio
            .relay_deploy_with_base(dep, &cf_base)
            .await
            .unwrap()
            .into_string();
        assert!(dep_html.contains("Cloudflare Relay deployed"));
        cf_task.await.unwrap();

        // Unmanaged studio rejects relay_page
        let um = Work::new("unmanaged");
        let rt = RuntimePaths::new(&um.0).unwrap();
        let um_file = um.0.join("custom.json");
        fs::write(
            &um_file,
            serde_json::to_string(&json!({
                "schemaVersion": 1,
                "stateDir": um.0.join("state").to_string_lossy(),
                "outputDir": um.0.join("outputs").to_string_lossy(),
                "logging": {"level": "ERROR", "directory": um.0.join("logs").to_string_lossy()},
                "connections": {}
            }))
            .unwrap(),
        )
        .unwrap();
        let cfg = config::load_config(
            &["--config".into(), um_file.to_string_lossy().into()],
            &HashMap::new(),
            &um.0,
        )
        .unwrap();
        let app = Application::new(
            cfg,
            None,
            Arc::new(Logger::new(&um.0.join("logs"), "ERROR")),
            rt,
            HashMap::new(),
            CancellationToken::new(),
        )
        .unwrap();
        let um_studio = Studio::new(Arc::new(app), 22500).unwrap();
        let um_html = um_studio
            .relay_page(&Form::default())
            .unwrap()
            .into_string();
        assert!(um_html.contains("external profile"));
    }
}
