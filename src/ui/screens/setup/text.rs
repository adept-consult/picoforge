//! Pure text helpers for the Setup screen (names, error wording).

/// OpenPGP stores the name as `Surname<<Given` (ISO 7501-1).
pub fn cardholder_name(given: &str, surname: &str) -> String {
    let clean = |s: &str| {
        s.replace('<', "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("<")
    };
    match (given.is_empty(), surname.is_empty()) {
        (true, true) => String::new(),
        (true, false) => clean(surname),
        (false, true) => clean(given),
        (false, false) => format!("{}<<{}", clean(surname), clean(given)),
    }
}

/// Inverse of [`cardholder_name`]: `(given, surname)`.
pub fn split_cardholder_name(name: &str) -> (String, String) {
    let unclean = |s: &str| s.replace('<', " ").trim().to_string();
    match name.split_once("<<") {
        Some((surname, given)) => (unclean(given), unclean(surname)),
        None => (unclean(name), String::new()),
    }
}

/// Turn device errors into something a person can act on.
pub fn friendly_error(e: &str) -> String {
    let has = |s: &str| e.contains(s);
    if has("0x31") {
        "the current PIN is wrong.".into()
    } else if has("0x32") || has("Authentication method blocked") || has("0x6983") {
        "this PIN is blocked. See the recovery notes on the last page.".into()
    } else if has("0x34") {
        "too many wrong tries in a row. Unplug the key, plug it back in, and try again.".into()
    } else if has("0x37") {
        "the key refused the new PIN (too short, too long or too easy to guess).".into()
    } else if has("0x30") {
        "the key didn't allow this change. Refresh and try again.".into()
    } else if let Some(i) = e.find("attempt(s) left") {
        // "Verification failed — N attempt(s) left"
        let n = e[..i].trim_end().rsplit(' ').next().unwrap_or("?");
        format!("the current PIN is wrong ({n} tries left).")
    } else if has("No device") || has("Could not open") {
        "the key couldn't be reached. Check it's plugged in.".into()
    } else {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cardholder_name_round_trip() {
        assert_eq!(cardholder_name("Ada", "Lovelace"), "Lovelace<<Ada");
        assert_eq!(
            cardholder_name("Mary Ann", "van der Berg"),
            "van<der<Berg<<Mary<Ann"
        );
        assert_eq!(cardholder_name("", "Smith"), "Smith");
        assert_eq!(cardholder_name("", ""), "");
        assert_eq!(
            split_cardholder_name("Lovelace<<Ada"),
            ("Ada".into(), "Lovelace".into())
        );
        assert_eq!(
            split_cardholder_name("van<der<Berg<<Mary<Ann"),
            ("Mary Ann".into(), "van der Berg".into())
        );
    }

    #[test]
    fn friendly_errors() {
        assert!(friendly_error("Device returned CTAP Error: 0x31").contains("wrong"));
        assert!(
            friendly_error("Device Error: Verification failed — 2 attempt(s) left")
                .contains("2 tries left")
        );
        assert!(friendly_error("Device returned CTAP Error: 0x34").contains("Unplug"));
        assert_eq!(friendly_error("something else"), "something else");
    }
}
