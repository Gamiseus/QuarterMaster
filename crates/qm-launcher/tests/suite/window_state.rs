#![allow(clippy::unwrap_used, clippy::expect_used)]
use qm_launcher_lib::window_state::{load, on_screen, save, Saved};

const ONE: [(i32, i32, u32, u32); 1] = [(0, 0, 1920, 1080)];

fn at(x: i32, y: i32) -> Saved {
    Saved {
        x,
        y,
        width: 1280,
        height: 800,
        maximized: false,
    }
}

#[test]
fn a_place_is_restored_only_where_the_window_can_be_reached() {
    assert!(on_screen(&at(100, 100), &ONE));
    // Mostly off the right edge, but enough of the top strip is left to drag.
    assert!(on_screen(&at(1800, 40), &ONE));
    // On a second screen that is no longer there, far off any edge, or under the bottom.
    assert!(!on_screen(&at(2500, 100), &ONE));
    assert!(!on_screen(&at(-32000, -32000), &ONE));
    assert!(!on_screen(&at(100, 1060), &ONE));
    // With that second screen plugged in it is fine.
    assert!(on_screen(&at(2500, 100), &[ONE[0], (1920, 0, 1920, 1080)]));
    assert!(!on_screen(&at(100, 100), &[]));
}

#[test]
fn the_place_is_kept_in_the_data_folder_and_a_damaged_file_is_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(load(tmp.path()), None);
    let saved = Saved {
        maximized: true,
        ..at(40, 60)
    };
    save(tmp.path(), &saved);
    assert_eq!(load(tmp.path()), Some(saved));
    std::fs::write(tmp.path().join("window.json"), "{ not json").unwrap();
    assert_eq!(load(tmp.path()), None);
    std::fs::write(
        tmp.path().join("window.json"),
        r#"{"x":0,"y":0,"width":10,"height":10,"maximized":false}"#,
    )
    .unwrap();
    assert_eq!(load(tmp.path()), None, "a size too small to use");
}
