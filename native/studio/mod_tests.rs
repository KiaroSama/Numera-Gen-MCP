use super::*;

#[test]
fn span_and_header_helpers_cover_all_edge_branches() {
    assert_eq!(span("bytes=0-9", 100), Some((0, 9)));
    assert_eq!(span("bytes=50-", 100), Some((50, 99)));
    assert_eq!(span("bytes=5-999", 10), Some((5, 9)));
    assert_eq!(span("bytes=0-5", 0), None);
    assert_eq!(span("bytes=-10", 100), None);
    assert_eq!(span("bytes=20-10", 100), None);
    assert_eq!(span("bytes=200-300", 100), None);
    assert_eq!(span("items=0-5", 100), None);
    assert_eq!(span("bytes=abc-def", 100), None);
    assert_eq!(span("bytes=0-1,2-3", 100), None);
    assert_eq!(span("bytes=0", 100), None);

    let mut headers = hyper::HeaderMap::new();
    assert!(!Studio::is_prefetch(&headers));
    headers.insert("sec-purpose", HeaderValue::from_static("prefetch"));
    assert!(Studio::is_prefetch(&headers));
    headers.clear();
    headers.insert("purpose", HeaderValue::from_static("preview"));
    assert!(Studio::is_prefetch(&headers));
    headers.clear();
    headers.insert("x-purpose", HeaderValue::from_static("prerender"));
    assert!(Studio::is_prefetch(&headers));
    headers.clear();
    headers.insert("sec-purpose", HeaderValue::from_static("navigate"));
    assert!(!Studio::is_prefetch(&headers));

    assert!(same("abc", "abc"));
    assert!(!same("abc", "abd"));
    assert!(!same("abc", "abcd"));

    let qm = query_map("a=1&b=hello+world");
    assert_eq!(qm.get("a").map(String::as_str), Some("1"));
    assert_eq!(qm.get("b").map(String::as_str), Some("hello world"));

    let ok_json = json_reply(StatusCode::CREATED, &json!({"ok": true})).unwrap();
    assert_eq!(ok_json.status(), StatusCode::CREATED);
    let err_page = forbidden_html(true);
    assert_eq!(err_page.status(), StatusCode::FORBIDDEN);
    let err_empty = forbidden_html(false);
    assert_eq!(err_empty.status(), StatusCode::FORBIDDEN);
    let styled = page_html("<h1>hi</h1>".to_owned());
    assert!(
        styled.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("text/html")
    );
}
