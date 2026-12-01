//! PIN checks the setup wizard runs before anything is sent to the key.
//!
//! They mirror the PIN rules in the pico-fido + OpenPGP/PIV merge firmware
//! (r5 and later), so a PIN the firmware would refuse is caught here and never
//! costs a retry. On firmware without those rules the checks still apply: a
//! repeated or sequential PIN is a weak PIN on any key.

/// What a PIN is for; decides its length limits and the wording of errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinKind {
    /// FIDO2 / passkey PIN: 6–63 bytes.
    Fido,
    /// OpenPGP user PIN (PW1): 6–127 bytes.
    PgpUser,
    /// OpenPGP admin PIN (PW3): 8–127 bytes.
    PgpAdmin,
    /// OpenPGP reset code: 8–127 bytes.
    PgpResetCode,
    /// PIV PIN: 6–8 bytes.
    PivPin,
    /// PIV PUK: 6–8 bytes.
    PivPuk,
}

impl PinKind {
    /// Inclusive (min, max) length in bytes.
    pub fn limits(self) -> (usize, usize) {
        match self {
            PinKind::Fido => (6, 63),
            PinKind::PgpUser => (6, 127),
            PinKind::PgpAdmin | PinKind::PgpResetCode => (8, 127),
            PinKind::PivPin | PinKind::PivPuk => (6, 8),
        }
    }

    /// Plain-language name used in messages.
    pub fn name(self) -> &'static str {
        match self {
            PinKind::Fido => "passkey PIN",
            PinKind::PgpUser => "GnuPG PIN",
            PinKind::PgpAdmin => "GnuPG admin PIN",
            PinKind::PgpResetCode => "reset code",
            PinKind::PivPin => "smart-card PIN",
            PinKind::PivPuk => "smart-card PUK",
        }
    }
}

/// The new PIN repeats a block of 1–4 characters (`111111`, `121212`, `12341234`).
fn is_periodic(pin: &[u8], period: usize) -> bool {
    pin.len() >= 2 * period && (period..pin.len()).all(|i| pin[i] == pin[i - period])
}

/// Every character is one more (or one less) than the one before (`123456`, `fedcba`).
fn is_run(pin: &[u8], step: i16) -> bool {
    pin.windows(2)
        .all(|w| i16::from(w[1]) - i16::from(w[0]) == step)
}

/// Same test as the firmware's `pin_quality_ok`.
pub fn is_weak(pin: &str) -> bool {
    let b = pin.as_bytes();
    b.len() < 2 || (1..=4).any(|p| is_periodic(b, p)) || is_run(b, 1) || is_run(b, -1)
}

/// Check a new PIN and its confirmation. `Ok(())` means it can be sent.
pub fn check_new(kind: PinKind, pin: &str, confirm: &str) -> Result<(), String> {
    let (min, max) = kind.limits();
    let name = kind.name();
    let len = pin.len();
    if len < min {
        return Err(format!("The new {name} must be at least {min} characters."));
    }
    if len > max {
        return Err(format!("The new {name} can be at most {max} characters."));
    }
    if pin.chars().any(|c| c.is_control()) {
        return Err(format!("The new {name} can't contain control characters."));
    }
    if is_weak(pin) {
        return Err(format!(
            "The new {name} is too easy to guess. Avoid repeats like 111111 or 121212 and runs like 123456 or 654321."
        ));
    }
    if pin != confirm {
        return Err(format!("The two entries for the new {name} don't match."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_pins_match_firmware_rules() {
        for weak in [
            "111111", "121212", "123123", "12341234", "abababab", "123456", "654321", "abcdefgh",
            "98765432", "1",
        ] {
            assert!(is_weak(weak), "{weak} should be weak");
        }
        for ok in [
            "482916",
            "48291673",
            "1234567a",
            "112233",
            "135791",
            "correct horse",
        ] {
            assert!(!is_weak(ok), "{ok} should be accepted");
        }
    }

    #[test]
    fn period_five_is_allowed_like_the_firmware() {
        // The firmware only checks periods 1-4.
        assert!(!is_weak("1234512345"));
    }

    #[test]
    fn length_limits() {
        assert!(check_new(PinKind::Fido, "48291", "48291").is_err());
        assert!(check_new(PinKind::Fido, "482916", "482916").is_ok());
        assert!(check_new(PinKind::PgpAdmin, "4829167", "4829167").is_err());
        assert!(check_new(PinKind::PgpAdmin, "48291673", "48291673").is_ok());
        assert!(check_new(PinKind::PivPin, "482916735", "482916735").is_err());
        assert!(check_new(PinKind::PivPuk, "48291673", "48291673").is_ok());
    }

    #[test]
    fn confirmation_must_match() {
        let e = check_new(PinKind::PgpUser, "482916", "482917").unwrap_err();
        assert!(e.contains("don't match"));
    }

    #[test]
    fn weak_is_reported_before_mismatch() {
        let e = check_new(PinKind::Fido, "123456", "").unwrap_err();
        assert!(e.contains("too easy"));
    }
}
