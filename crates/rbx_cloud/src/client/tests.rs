use super::*;

#[test]
fn an_anonymous_client_has_no_session_and_no_key() {
    let client = Client::anonymous();
    assert!(!client.is_signed_in());
    assert!(matches!(
        client.require_session(),
        Err(CloudError::NotSignedIn)
    ));
    assert!(matches!(
        client.require_api_key(),
        Err(CloudError::NoApiKey)
    ));
}

#[test]
fn a_fixed_session_is_used_whatever_is_installed() {
    let client = Client::with_session(SessionCookie::new("fixed"));
    assert_eq!(client.require_session().unwrap().expose_secret(), "fixed");
}

#[test]
fn a_session_write_is_sent_again_with_a_fresh_csrf_token() {
    let (root, served) = crate::web::serve::serve(vec![
        (403, "x-csrf-token: fresh-token\r\n", "{}"),
        (200, "", "{\"ok\":true}"),
    ]);
    let client = Client::with_session(SessionCookie::mock());
    let url = format!("{root}/w");
    let response = client
        .post_json_raw(&url, Auth::Session, &serde_json::json!({"a": 1}))
        .unwrap();
    assert_eq!(response.status, 200);
    let requests = served.join().unwrap();
    assert_eq!(requests.len(), 2);
    let second = requests[1].to_lowercase();
    assert!(second.contains("x-csrf-token: fresh-token"), "{second}");
    assert!(second.contains("cookie: .roblosecurity=rbx-native-mock-session"));
}

#[test]
fn a_session_get_never_follows_a_redirect() {
    let (root, served) = crate::web::serve::serve(vec![(
        302,
        "location: http://127.0.0.1:9/elsewhere\r\n",
        "",
    )]);
    let client = Client::with_session(SessionCookie::mock());
    let response = client
        .get_raw(&format!("{root}/r"), Auth::Session, true)
        .unwrap();
    assert_eq!(response.status, 302);
    assert_eq!(served.join().unwrap().len(), 1);
}

#[test]
fn a_session_is_never_sent_to_a_host_outside_the_allowlist() {
    let client = Client::with_session(SessionCookie::new("real"));
    let err = client
        .get_raw("https://example.com/x?secret=1", Auth::Session, true)
        .unwrap_err();
    assert!(matches!(err, CloudError::NotRoblox(ref host) if host == "example.com"));
}

#[test]
fn a_json_write_names_bare_application_json() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // Read the whole request (head and body) before replying: closing a
        // socket with unread bytes makes Windows reset the connection.
        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = stream.read(&mut buf).unwrap();
            request.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&request).to_lowercase();
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text[..end]
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if request.len() >= end + 4 + length {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}");
        String::from_utf8_lossy(&request).to_lowercase()
    });
    let client = Client::anonymous()
        .with_api_key(ApiKey::new("k"))
        .with_apis_root(root.clone());
    let body = serde_json::json!({"data": 1});
    let response = client
        .send_json(Method::Post, &format!("{root}/q"), Some(&body))
        .unwrap();
    assert_eq!(response.status, 200);
    let head = seen.join().unwrap();
    assert!(
        head.contains("content-type: application/json\r\n"),
        "{head}"
    );
}

/// A signed upload whose token went stale while the session sat idle.
fn stale_upload(replies: Vec<(u16, &'static str, &'static str)>) -> (u16, Vec<String>) {
    let (root, served) = crate::web::serve::serve(replies);
    let session = SessionCookie::mock();
    *session.csrf.lock().unwrap() = "stale".into();
    let client = Client::with_session(session);
    let response = client
        .upload_stream_raw(
            &format!("{root}/u"),
            Auth::Session,
            false,
            "image/png",
            || Ok((4, &b"PNG!"[..])),
        )
        .unwrap();
    (response.status, served.join().unwrap())
}

#[test]
fn a_streamed_upload_is_sent_again_with_a_fresh_csrf_token() {
    let (status, requests) = stale_upload(vec![
        (
            403,
            "x-csrf-token: fresh\r\n",
            "{\"errors\":[{\"message\":\"XSRF token invalid\"}]}",
        ),
        (200, "", "{}"),
    ]);
    assert_eq!(status, 200);
    assert_eq!(requests.len(), 2);
    assert!(requests[0].to_lowercase().contains("x-csrf-token: stale"));
    let second = requests[1].to_lowercase();
    assert!(second.contains("x-csrf-token: fresh"), "{second}");
    assert!(
        second.ends_with("png!"),
        "the body goes out whole again: {second}"
    );
}

#[test]
fn a_streamed_upload_gives_up_after_a_second_csrf_refusal() {
    let (status, requests) = stale_upload(vec![
        (403, "x-csrf-token: fresh\r\n", "{}"),
        (403, "x-csrf-token: fresher\r\n", "{}"),
    ]);
    assert_eq!(status, 403);
    assert_eq!(requests.len(), 2);
}

/// A place over ureq's own 10 MB limit is read whole.
#[test]
fn a_big_answer_is_read_whole() {
    let size = 11 * 1024 * 1024;
    let body = ureq::Body::builder().data(vec![7u8; size]);
    let response = run(Ok(ureq::http::Response::new(body))).unwrap();
    assert_eq!(response.body.len(), size);
}
