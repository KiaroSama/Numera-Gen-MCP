use super::*;
use crate::services::media_request::Request;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::handshake::server::{Request as WsRequest, Response};

fn test_model(provider: &str, id: &str, engine: &str, mode: &str) -> Model {
    Model {
        provider: provider.into(),
        id: id.into(),
        name: id.into(),
        modes: vec![mode.into()],
        engine: engine.into(),
        limits: json!({}),
        note: None,
    }
}

#[test]
fn ws_helpers_and_prepare_validate_inputs() {
    assert!(handles("openai-realtime"));
    assert!(handles("gemini-live"));
    assert!(handles("qwen-realtime"));
    assert!(!handles("other"));
    assert!(supports_mode("openai-realtime", "text-to-audio"));
    assert!(supports_mode("gemini-live", "audio-to-audio"));
    assert!(!supports_mode("qwen-realtime", "text-to-image"));
    assert_eq!(allowed_fields("openai-realtime"), "voice instructions");
    assert_eq!(allowed_fields("gemini-live"), "voice language_code");
    assert_eq!(allowed_fields("other"), "");

    assert_eq!(
        ws_url(
            "openai-realtime",
            "https://api.openai.com/v1",
            "gpt-realtime"
        )
        .unwrap(),
        "wss://api.openai.com/v1/realtime?model=gpt-realtime"
    );
    assert_eq!(
        ws_url(
            "qwen-realtime",
            "https://ws.example.com/api/v1",
            "qwen-audio-3.1-live"
        )
        .unwrap(),
        "wss://ws.example.com/api-ws/v1/realtime?model=qwen-audio-3.1-live"
    );
    assert_eq!(
        ws_url(
            "gemini-live",
            "http://127.0.0.1:9999/v1beta",
            "gemini-live-1"
        )
        .unwrap(),
        "ws://127.0.0.1:9999/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
    );
    assert!(ws_url("openai-realtime", "http://evil.example/v1", "m").is_err());
    assert!(ws_url("openai-realtime", "not-a-url", "m").is_err());
    assert!(ws_url("unknown", "https://api.example.com", "m").is_err());

    let wav = build_wav_pcm16(&[0u8; 8], 24_000, 1);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(wav.len(), 52);

    assert_eq!(
        strip_data_uri("data:audio/mp3;base64,QQ=="),
        ("audio/mp3", "QQ==")
    );
    assert_eq!(strip_data_uri("QQ=="), ("audio/pcm", "QQ=="));

    let m = test_model("openai", "gpt-realtime", "openai-realtime", "text-to-audio");
    let req = Request {
        request_id: None,
        connection: Some("c".into()),
        model: Some(m.id.clone()),
        mode: "text-to-audio".into(),
        prompt: Some("Say hello".into()),
        references: vec![],
        parameters: json!({}),
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    };
    let params = json!({"voice":"alloy","instructions":"brief"});
    let input = Input {
        model: &m,
        request: &req,
        refs: &[],
        parameters: &params,
        connection: &crate::compat::value::json!({}),
    };
    let op = prepare(&input).unwrap();
    assert_eq!(op.path, "realtime-ws:openai-realtime");
    assert_eq!(op.data["voice"], "alloy");

    // Empty prompt fails
    let mut bad_req = req.clone();
    bad_req.prompt = Some("   ".into());
    let bad_input = Input {
        request: &bad_req,
        ..input
    };
    assert!(prepare(&bad_input).is_err());
}

#[tokio::test]
async fn loopback_openai_and_gemini_realtime_roundtrip() {
    // OpenAI GA loopback server
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_hdr_async(
            stream,
            |request: &WsRequest, response: Response| {
                assert!(!request.headers().contains_key("openai-beta"));
                assert_eq!(request.uri().query(), Some("model=gpt-realtime-2.1-mini"));
                Ok(response)
            },
        )
        .await
        .unwrap();
        let frame = ws.next().await.unwrap().unwrap();
        let request: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        assert_eq!(request["type"], "response.create");
        assert_eq!(request["response"]["output_modalities"], json!(["audio"]));
        assert_eq!(
            request["response"]["audio"]["output"]["format"],
            json!({"type":"audio/pcm","rate":24000})
        );
        assert_eq!(request["response"]["audio"]["output"]["voice"], "alloy");
        assert_eq!(request["response"]["input"][0]["content"][0]["text"], "hi");
        let pcm_b64 = STANDARD.encode([1u8, 2, 3, 4, 5, 6]);
        let delta = json!({"type":"response.output_audio.delta","delta":pcm_b64});
        ws.send(Message::Text(delta.to_string().into()))
            .await
            .unwrap();
        let done = json!({"type":"response.done","response":{"status":"completed"}});
        ws.send(Message::Text(done.to_string().into()))
            .await
            .unwrap();
    });
    let m = test_model("openai", "gpt-realtime-2.1-mini", "openai-realtime", "text-to-audio");
    let conn = PinnedConnection::from_test(
        crate::compat::value::json!({
            "provider": "openai",
            "baseUrl": format!("http://127.0.0.1:{}/v1", addr.port()),
        }),
        std::collections::HashMap::from([
            ("Authorization".into(), "Bearer test-key".into()),
            ("OpenAI-Beta".into(), "realtime=v1".into()),
        ]),
    );
    let op = Operation::new(
        "realtime-ws:openai-realtime",
        json!({"prompt":"hi","voice":"alloy"}),
    );
    let outcome = submit(&m, &conn, &op, 1024 * 1024, &CancellationToken::new())
        .await
        .unwrap();
    match outcome {
        Outcome::Complete(arts) => {
            let encoded = arts[0].url.strip_prefix("data:audio/wav;base64,").unwrap();
            let bytes = STANDARD.decode(encoded).unwrap();
            assert_eq!(bytes, build_wav_pcm16(&[1, 2, 3, 4, 5, 6], 24_000, 1));
        }
        _ => panic!("expected wav artifact"),
    }
    srv.await.unwrap();

    // Gemini Live loopback server
    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let srv2 = tokio::spawn(async move {
        let (stream, _) = listener2.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let _ = ws.next().await; // setup
        ws.send(Message::Text(
            json!({"setupComplete":{}}).to_string().into(),
        ))
        .await
        .unwrap();
        let _ = ws.next().await; // clientContent
        let pcm_b64 = STANDARD.encode([9u8, 8, 7, 6]);
        let chunk = json!({
            "serverContent": {
                "modelTurn": {"parts": [{"inlineData": {"mimeType": "audio/pcm", "data": pcm_b64}}]},
                "turnComplete": true
            }
        });
        ws.send(Message::Text(chunk.to_string().into()))
            .await
            .unwrap();
    });
    let gm = test_model("google", "gemini-live-1", "gemini-live", "text-to-audio");
    let gconn = PinnedConnection::from_test(
        crate::compat::value::json!({
            "provider": "google",
            "baseUrl": format!("http://127.0.0.1:{}/v1beta", addr2.port()),
        }),
        std::collections::HashMap::from([("x-goog-api-key".into(), "test".into())]),
    );
    let gop = Operation::new(
        "realtime-ws:gemini-live",
        json!({"prompt":"hi","voice":"Aoede"}),
    );
    let gout = submit(&gm, &gconn, &gop, 1024 * 1024, &CancellationToken::new())
        .await
        .unwrap();
    match gout {
        Outcome::Complete(arts) => assert!(arts[0].url.starts_with("data:audio/wav;base64,")),
        _ => panic!("expected gemini wav"),
    }
    srv2.await.unwrap();
}

#[tokio::test]
async fn loopback_errors_empty_and_size_limit() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let _ = ws.next().await;
        ws.send(Message::Text(
            json!({"type":"error","error":{"message":"bad key"}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    });
    let m = test_model("openai", "gpt-realtime", "openai-realtime", "text-to-audio");
    let conn = PinnedConnection::from_test(
        crate::compat::value::json!({
            "provider": "openai",
            "baseUrl": format!("http://127.0.0.1:{}/v1", addr.port()),
        }),
        std::collections::HashMap::from([("Authorization".into(), "Bearer k".into())]),
    );
    let op = Operation::new("realtime-ws:openai-realtime", json!({"prompt":"hi"}));
    let err = submit(&m, &conn, &op, 1024, &CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.code, "provider_rejection");
    srv.await.unwrap();

    // Cancelled token
    let token = CancellationToken::new();
    token.cancel();
    let err = submit(&m, &conn, &op, 1024, &token).await.unwrap_err();
    assert_eq!(err.code, "cancelled");
}

#[test]
fn ws_url_and_prepare_error_branches() {
    assert!(ws_url("openai-realtime", "not-a-url", "m").is_err());
    assert!(ws_url("openai-realtime", "http://api.openai.com/v1", "m").is_err());
    assert!(ws_url("unknown-ws", "https://api.example.com", "m").is_err());
    assert_eq!(
        ws_url(
            "gemini-live",
            "https://generativelanguage.googleapis.com:8443",
            "gemini-live-1"
        )
        .unwrap(),
        "wss://generativelanguage.googleapis.com:8443/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
    );

    let m = test_model("openai", "gpt-realtime", "openai-realtime", "text-to-audio");
    let conn =
        crate::compat::value::json!({"provider": "openai", "baseUrl": "https://api.openai.com/v1"});
    let req_ws = Request {
        request_id: None,
        connection: Some("c".into()),
        model: Some("gpt-realtime".into()),
        mode: "text-to-audio".into(),
        prompt: Some("   ".into()),
        references: vec![],
        parameters: json!({}),
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    };
    assert!(
        prepare(&Input {
            model: &m,
            request: &req_ws,
            refs: &[],
            parameters: &json!({}),
            connection: &conn
        })
        .is_err()
    );

    let req_ok = Request {
        prompt: Some("hi".into()),
        ..req_ws.clone()
    };
    let r_aud = crate::media::fal::Reference {
        kind: Kind::Audio,
        role: "audio".into(),
        url: "data:audio/wav;base64,AA==".into(),
    };
    assert!(
        prepare(&Input {
            model: &m,
            request: &req_ok,
            refs: std::slice::from_ref(&r_aud),
            parameters: &json!({}),
            connection: &conn,
        })
        .is_err()
    );

    let op = prepare(&Input {
        model: &m,
        request: &req_ok,
        refs: &[],
        parameters: &json!({"voice": "alloy", "instructions": "calm", "language_code": "en-US"}),
        connection: &conn,
    })
    .unwrap();
    assert_eq!(op.data()["voice"], "alloy");
    assert_eq!(op.data()["instructions"], "calm");
    assert_eq!(op.data()["language_code"], "en-US");

    let req_a2a = Request {
        mode: "audio-to-audio".into(),
        ..req_ok
    };
    assert!(
        prepare(&Input {
            model: &m,
            request: &req_a2a,
            refs: &[],
            parameters: &json!({}),
            connection: &conn
        })
        .is_err()
    );
    let op2 = prepare(&Input {
        model: &m,
        request: &req_a2a,
        refs: &[r_aud],
        parameters: &json!({}),
        connection: &conn,
    })
    .unwrap();
    assert_eq!(op2.data()["audio"], "data:audio/wav;base64,AA==");
}

#[tokio::test]
async fn loopback_empty_close_and_payload_limit() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        for _ in 0..3 {
            let _ = ws.next().await;
        }
        ws.send(Message::Text(
            json!({"type": "response.done"}).to_string().into(),
        ))
        .await
        .unwrap();
    });
    let m = test_model("qwen", "qwen-audio-live", "qwen-realtime", "text-to-audio");
    let conn = PinnedConnection::from_test(
        crate::compat::value::json!({"provider": "qwen", "baseUrl": format!("http://127.0.0.1:{}", addr.port())}),
        std::collections::HashMap::from([("Authorization".into(), "Bearer k".into())]),
    );
    let op = Operation::new("realtime-ws:qwen-realtime", json!({"prompt": "hi"}));
    assert!(
        submit(&m, &conn, &op, 1024, &CancellationToken::new())
            .await
            .is_err()
    );
    srv.await.unwrap();

    // Oversized audio chunk
    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let srv2 = tokio::spawn(async move {
        let (stream, _) = listener2.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        for _ in 0..3 {
            let _ = ws.next().await;
        }
        let b64 = STANDARD.encode(vec![0u8; 128]);
        ws.send(Message::Text(
            json!({"type": "response.output_audio.delta", "delta": b64})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    });
    let conn2 = PinnedConnection::from_test(
        crate::compat::value::json!({"provider": "qwen", "baseUrl": format!("http://127.0.0.1:{}", addr2.port())}),
        std::collections::HashMap::from([("Authorization".into(), "Bearer k".into())]),
    );
    let err = submit(&m, &conn2, &op, 64, &CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.code, "payload_too_large");
    srv2.await.unwrap();
}

#[tokio::test]
async fn loopback_binary_close_and_gemini_error_branches() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let _ = ws.next().await;
        ws.send(Message::Binary(vec![0xff, 0xfe].into()))
            .await
            .unwrap();
        let b64 = STANDARD.encode([0u8, 0u8, 1u8, 0u8]);
        let frame = json!({"type": "response.output_audio.delta", "delta": b64}).to_string();
        ws.send(Message::Binary(frame.into_bytes().into()))
            .await
            .unwrap();
        ws.send(Message::Close(None)).await.unwrap();
    });
    let m = test_model("openai", "gpt-realtime", "openai-realtime", "text-to-audio");
    let conn = PinnedConnection::from_test(
        crate::compat::value::json!({"provider": "openai", "baseUrl": format!("http://127.0.0.1:{}", addr.port())}),
        std::collections::HashMap::from([("Authorization".into(), "Bearer k".into())]),
    );
    let op = Operation::new("realtime-ws:openai-realtime", json!({"prompt": "hi"}));
    assert!(
        submit(&m, &conn, &op, 1024, &CancellationToken::new())
            .await
            .is_err()
    );
    srv.await.unwrap();

    // Gemini oversized audio + string error event
    let l2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a2 = l2.local_addr().unwrap();
    let s2 = tokio::spawn(async move {
        let (stream, _) = l2.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let _ = ws.next().await;
        ws.send(Message::Text(json!({"error": "quota"}).to_string().into()))
            .await
            .unwrap();
    });
    let mg = test_model("google", "gemini-live-1", "gemini-live", "text-to-audio");
    let cg = PinnedConnection::from_test(
        crate::compat::value::json!({"provider": "google", "baseUrl": format!("http://127.0.0.1:{}", a2.port())}),
        std::collections::HashMap::new(),
    );
    let opg = Operation::new("realtime-ws:gemini-live", json!({"prompt": "hi"}));
    let err = submit(&mg, &cg, &opg, 1024, &CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.code, "provider_rejection");
    s2.await.unwrap();

    // OpenAI invalid base64 delta
    let l3 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a3 = l3.local_addr().unwrap();
    let s3 = tokio::spawn(async move {
        let (stream, _) = l3.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let _ = ws.next().await;
        ws.send(Message::Text(
            json!({"type": "response.output_audio.delta", "delta": "!!!not-base64!!!"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    });
    let c3 = PinnedConnection::from_test(
        crate::compat::value::json!({"provider": "openai", "baseUrl": format!("http://127.0.0.1:{}", a3.port())}),
        std::collections::HashMap::from([("Authorization".into(), "Bearer k".into())]),
    );
    assert!(
        submit(&m, &c3, &op, 1024, &CancellationToken::new())
            .await
            .is_err()
    );
    s3.await.unwrap();
}

#[tokio::test]
async fn openai_partial_or_malformed_completion_never_saves_audio() {
    for (status, samples) in [
        ("failed", vec![1u8, 2]),
        ("incomplete", vec![1, 2]),
        ("cancelled", vec![1, 2]),
        ("completed", vec![1]),
        ("completed", vec![]),
        ("", vec![1, 2]),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let delta = json!({"type":"response.output_audio.delta","delta":STANDARD.encode(samples)});
            ws.send(Message::Text(delta.to_string().into())).await.unwrap();
            let done = json!({"type":"response.done","response":{"status":status}});
            ws.send(Message::Text(done.to_string().into())).await.unwrap();
        });
        let model = test_model("openai", "gpt-realtime-2.1-mini", "openai-realtime", "text-to-audio");
        let connection = PinnedConnection::from_test(
            crate::compat::value::json!({"provider":"openai","baseUrl": format!("http://127.0.0.1:{}/v1", addr.port())}),
            std::collections::HashMap::new(),
        );
        let op = Operation::new("realtime-ws:openai-realtime", json!({"prompt":"hello"}));
        assert!(
            submit(&model, &connection, &op, 1024, &CancellationToken::new()).await.is_err(),
            "unexpected artifact for terminal status {status}"
        );
        server.await.unwrap();
    }
}

#[test]
fn openai_ga_frame_uses_pcm_not_wav_container() {
    let model = test_model("openai", "gpt-realtime", "openai-realtime", "audio-to-audio");
    let pcm = [1u8, 0, 2, 0];
    let wav = build_wav_pcm16(&pcm, 24_000, 1);
    let uri = format!("data:audio/wav;base64,{}", STANDARD.encode(wav));
    let frame = build_openai_ga_frame(&model, &json!({"prompt":"respond","audio":uri})).unwrap();
    assert_eq!(
        frame["response"]["input"][0]["content"][1]["audio"],
        STANDARD.encode(pcm)
    );
    assert!(openai_input_pcm("data:audio/mp3;base64,QQ==").is_err());
    let stereo = build_wav_pcm16(&pcm, 24_000, 2);
    assert!(
        openai_input_pcm(&format!("data:audio/wav;base64,{}", STANDARD.encode(stereo))).is_err()
    );
    let bad_rate = build_wav_pcm16(&pcm, 48_000, 1);
    assert!(
        openai_input_pcm(&format!("data:audio/wav;base64,{}", STANDARD.encode(bad_rate))).is_err()
    );
}
