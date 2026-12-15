//! The READMEs name the real settings file and every config key with its default.

use sweep::config::{Config, FILE};

#[test]
fn readmes_match_the_code() {
    let defaults = serde_json::to_value(Config::default()).unwrap();
    for readme in [
        include_str!("../README.md"),
        include_str!("../README.tr.md"),
    ] {
        assert!(readme.contains(&format!("%USERPROFILE%\\.config\\aea\\.sweep\\{FILE}")));
        for (key, value) in defaults.as_object().unwrap() {
            assert!(readme.contains(&format!("| `{key}` |")), "{key}");
            if value.is_number() {
                assert!(
                    readme.contains(&format!("| `{key}` | `{value}` |")),
                    "{key} = {value}"
                );
            }
        }
    }
}
