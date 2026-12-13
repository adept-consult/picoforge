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

/// The longest name the key can hold: a 32-byte field including the final zero.
pub const KEY_NAME_MAX: usize = 31;

/// Check a name for the key. The key reports it as its USB product name, so
/// it must be plain printable ASCII.
pub fn check_key_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Type a name for the key.".into());
    }
    if !name.chars().all(|c| (' '..='~').contains(&c)) {
        return Err(
            "Use only plain letters, numbers, spaces and common punctuation in the key name."
                .into(),
        );
    }
    if name.len() > KEY_NAME_MAX {
        return Err(format!(
            "The key name can be at most {KEY_NAME_MAX} characters."
        ));
    }
    Ok(())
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

/// The welcome page's GnuPG line. The card reports tries left, never whether a
/// PIN was changed, so say so instead of implying the PINs are set.
pub(super) fn pgp_pin_status(p: &crate::hal::applets::openpgp::PgpInfo) -> String {
    let mut t = format!(
        "Tries left: PIN {}, admin PIN {}. The key can't tell whether these were \
         changed; if you never changed them they are 123456 and 12345678.",
        p.pw1_retries, p.pw3_retries
    );
    if !p.keys.iter().any(|k| k.present) {
        t.push_str(" No GnuPG keys on the key yet.");
    }
    t
}

/// Seconds the key waits for a button press once setup turns that on.
pub const SETUP_TOUCH_TIMEOUT: u8 = 15;

/// True when the key doesn't ask for a button press. Pico Keys firmware only
/// waits for the button once a touch timeout is stored; with none (or 0) it
/// approves every request on its own.
pub fn needs_touch_timeout(touch_timeout: Option<u8>) -> bool {
    matches!(touch_timeout, None | Some(0))
}

/// The Welcome page's line about the button: (text, needs attention).
pub fn button_press_status(touch_timeout: Option<u8>) -> (String, bool) {
    match touch_timeout {
        Some(t) if t > 0 => (
            format!("Required: you have {t} seconds to press it."),
            false,
        ),
        _ => (
            format!(
                "Not required yet, so anything that knows your passkey PIN can use the key \
                 without you touching it. Starting setup turns it on ({SETUP_TOUCH_TIMEOUT} \
                 seconds to press). The key asks you to press its button to accept the change."
            ),
            true,
        ),
    }
}

/// The summary's line about the button when setup didn't change it.
pub fn button_press_line(touch_timeout: Option<u8>) -> (String, String, bool) {
    match touch_timeout {
        Some(t) if t > 0 => (
            "Button press".into(),
            format!("Required ({t} seconds to press)."),
            false,
        ),
        _ => (
            "Button press".into(),
            "Not required. Turn it on under Advanced tools → Configuration → Touch timeout.".into(),
            true,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pgp(pw1: u8, pw3: u8, with_key: bool) -> crate::hal::applets::openpgp::PgpInfo {
        use crate::hal::applets::openpgp::{PgpInfo, PgpKey, PgpSlot};
        PgpInfo {
            version: [3, 4, 0],
            serial: 0,
            name: String::new(),
            login: String::new(),
            url: String::new(),
            lang: String::new(),
            sex: 0x39,
            pw1_retries: pw1,
            rc_retries: 0,
            pw3_retries: pw3,
            keys: vec![PgpKey {
                slot: PgpSlot::Sig,
                present: with_key,
                algo: String::new(),
                fingerprint: String::new(),
                touch: false,
            }],
        }
    }

    #[test]
    fn button_press_needs_a_stored_timeout() {
        assert!(needs_touch_timeout(None));
        assert!(needs_touch_timeout(Some(0)));
        assert!(!needs_touch_timeout(Some(15)));
        assert!(button_press_status(None).1);
        assert!(!button_press_status(Some(30)).1);
        assert!(button_press_status(Some(30)).0.contains("30 seconds"));
        assert!(button_press_line(Some(0)).2);
    }

    #[test]
    fn pgp_pin_status_never_claims_pins_are_set() {
        let blank = pgp_pin_status(&pgp(3, 3, false));
        assert!(blank.starts_with("Tries left: PIN 3, admin PIN 3."));
        assert!(blank.contains("123456 and 12345678"));
        assert!(blank.ends_with("No GnuPG keys on the key yet."));
        let used = pgp_pin_status(&pgp(2, 3, true));
        assert!(used.starts_with("Tries left: PIN 2, admin PIN 3."));
        assert!(!used.contains("No GnuPG keys"));
    }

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
    fn key_names() {
        assert!(check_key_name("Primary key").is_ok());
        assert!(check_key_name("Backup key #2 (safe)").is_ok());
        assert!(check_key_name("").is_err());
        assert!(check_key_name("Clé de secours").is_err());
        assert!(check_key_name(&"x".repeat(31)).is_ok());
        assert!(check_key_name(&"x".repeat(32)).is_err());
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
