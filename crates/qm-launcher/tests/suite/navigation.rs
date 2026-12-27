//! The navigation guard keeps the webview on the app origin.
use qm_launcher_lib::navigation::is_app_url;
use tauri::Url;

fn url(s: &str) -> Url {
    Url::parse(s).unwrap_or_else(|e| panic!("bad test url {s}: {e}"))
}

#[test]
fn blocks_everything_else() {
    for bad in [
        "https://example.com/",
        "http://localhost:5173/",
        "https://tauri.localhost.evil.com/",
        "http://tauri.localhost:8080/",
        "tauri://evil/",
        "file:///C:/Windows/System32/cmd.exe",
        "javascript:alert(1)",
        "data:text/html,<p>x</p>",
        "about:srcdoc",
    ] {
        assert!(!is_app_url(&url(bad), None), "{bad} should be blocked");
    }
}
