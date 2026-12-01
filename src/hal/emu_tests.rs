//! End-to-end checks of the OpenPGP and PIV wire code against a real Pico
//! card (or the Pico firmware emulator behind a vpcd virtual reader).
//!
//! These tests change and reset the card, so they only run when
//! `PICOFORGE_CARD_TESTS=1` is set. Use a blank or test key:
//!
//! ```sh
//! PICOFORGE_CARD_TESTS=1 cargo test --release card_ -- --test-threads=1 --nocapture
//! ```

use crate::hal::applets::{openpgp, piv};
use crate::hal::firmwares::AnyFirmware;
use crate::hal::io::{self, MgmAuth};
use crate::hal::rescue;
use crate::hal::rescue::constants::{USB_CAP_OPENPGP, USB_CAP_PIV};
use crate::hal::types::FirmwareType;

const DEFAULT_MGM: [u8; 24] = [
    1, 2, 3, 4, 5, 6, 7, 8, 1, 2, 3, 4, 5, 6, 7, 8, 1, 2, 3, 4, 5, 6, 7, 8,
];

fn enabled() -> bool {
    std::env::var("PICOFORGE_CARD_TESTS").as_deref() == Ok("1")
}

fn mgm() -> MgmAuth {
    MgmAuth::Key {
        key: DEFAULT_MGM.to_vec(),
        algo: piv::ALGO_AES192,
    }
}

fn step<T, E: std::fmt::Debug>(name: &str, r: Result<T, E>) -> T {
    match r {
        Ok(v) => {
            println!("ok   {name}");
            v
        }
        Err(e) => panic!("FAIL {name}: {e:?}"),
    }
}

/// Management applet → applet gating, the change this branch makes.
#[test]
fn card_management_gating() {
    if !enabled() {
        return;
    }
    let apps = step(
        "read management config over PC/SC",
        rescue::read_management_config(),
    );
    println!(
        "     usb_supported={:#06x} usb_enabled={:#06x}",
        apps.usb_supported, apps.usb_enabled
    );
    assert!(
        apps.usb_supported & USB_CAP_OPENPGP != 0,
        "card should report OpenPGP"
    );
    assert!(
        apps.usb_supported & USB_CAP_PIV != 0,
        "card should report PIV"
    );
    let fw = AnyFirmware::new(FirmwareType::PicoFido, "8.2")
        .with_supported_apps(Some(apps.usb_supported));
    assert!(fw.openpgp_features().is_some() && fw.piv_features().is_some());
    assert!(fw.oath_features().is_some() && fw.otp_features().is_some());
    assert!(
        !fw.piv_features().unwrap().extended_algos,
        "Pico PIV has no Ed25519/X25519/RSA-4096 generation"
    );
    let stock = AnyFirmware::new(FirmwareType::PicoFido, "8.2").with_supported_apps(Some(0x0223));
    assert!(
        stock.openpgp_features().is_none() && stock.piv_features().is_none(),
        "stock pico-fido (no OpenPGP/PIV bits) keeps the screens off"
    );
    println!("ok   OpenPGP and PIV screens enabled for this card");
}

#[test]
fn card_openpgp() {
    if !enabled() {
        return;
    }
    let info = step("read OpenPGP info", io::openpgp_read_info());
    println!("     {info:?}");

    step(
        "change user PIN",
        io::openpgp_change_user_pin("123456".into(), "654321".into()),
    );
    step(
        "change user PIN back",
        io::openpgp_change_user_pin("654321".into(), "123456".into()),
    );
    step(
        "change admin PIN",
        io::openpgp_change_admin_pin("12345678".into(), "87654321".into()),
    );
    step(
        "change admin PIN back",
        io::openpgp_change_admin_pin("87654321".into(), "12345678".into()),
    );
    step(
        "set cardholder",
        io::openpgp_set_cardholder(
            "12345678".into(),
            "Test<<User".into(),
            "tuser".into(),
            "https://example.com/key.asc".into(),
            "en".into(),
            b'1',
        ),
    );
    step(
        "set reset code",
        io::openpgp_set_reset_code("12345678".into(), "11223344".into()),
    );
    step(
        "unblock user PIN with reset code",
        io::openpgp_unblock_with_code("11223344".into(), "123456".into()),
    );
    step(
        "unblock user PIN with admin PIN",
        io::openpgp_unblock_with_admin("12345678".into(), "123456".into()),
    );
    step(
        "clear reset code",
        io::openpgp_set_reset_code("12345678".into(), String::new()),
    );

    for (slot, choice, label) in [
        (openpgp::PgpSlot::Sig, 9u8, "Ed25519"),
        (openpgp::PgpSlot::Dec, 9u8, "Cv25519"),
        (openpgp::PgpSlot::Aut, 3u8, "P-256"),
        (openpgp::PgpSlot::Sig, 0u8, "RSA-2048"),
    ] {
        step(
            &format!("generate {label} in {} slot", slot.label()),
            io::openpgp_generate("12345678".into(), slot, choice),
        );
    }
    step(
        "touch on (Sig)",
        io::openpgp_set_touch("12345678".into(), openpgp::PgpSlot::Sig, true),
    );
    step(
        "touch off (Sig)",
        io::openpgp_set_touch("12345678".into(), openpgp::PgpSlot::Sig, false),
    );

    let info = step("read OpenPGP info after changes", io::openpgp_read_info());
    println!("     {info:?}");

    step("factory reset OpenPGP", io::openpgp_reset());
    let info = step("read OpenPGP info after reset", io::openpgp_read_info());
    println!("     {info:?}");
    assert_eq!(
        (info.pw1_retries, info.pw3_retries),
        (3, 3),
        "reset must leave the default PINs usable (3 tries each)"
    );
    assert!(
        info.keys.iter().all(|k| !k.present),
        "reset must remove all keys"
    );
    step(
        "default admin PIN works after reset",
        io::openpgp_set_reset_code("12345678".into(), String::new()),
    );
}

#[test]
fn card_piv() {
    if !enabled() {
        return;
    }
    let info = step("read PIV info", io::piv_read_info());
    println!("     {info:?}");

    step(
        "change PIV PIN",
        io::piv_change_pin("123456".into(), "654321".into()),
    );
    step(
        "change PIV PIN back",
        io::piv_change_pin("654321".into(), "123456".into()),
    );
    step(
        "change PUK",
        io::piv_change_puk("12345678".into(), "87654321".into()),
    );
    step(
        "change PUK back",
        io::piv_change_puk("87654321".into(), "12345678".into()),
    );

    step(
        "generate P-256 in 9A",
        io::piv_generate(
            piv::SLOT_9A,
            piv::ALGO_ECCP256,
            piv::PIN_POLICY_DEFAULT,
            0,
            mgm(),
        ),
    );
    step(
        "generate RSA-2048 in 9C",
        io::piv_generate(
            piv::SLOT_9C,
            piv::ALGO_RSA2048,
            piv::PIN_POLICY_DEFAULT,
            0,
            mgm(),
        ),
    );
    step(
        "generate P-384 in 9E",
        io::piv_generate(
            piv::SLOT_9E,
            piv::ALGO_ECCP384,
            piv::PIN_POLICY_DEFAULT,
            0,
            mgm(),
        ),
    );
    let att = step("attest 9A", io::piv_attest(piv::SLOT_9A));
    println!("     attestation certificate: {} bytes", att.len());

    // Store the attestation certificate as 9A's certificate, read it back, delete it.
    step(
        "import certificate into 9A",
        io::piv_import_cert(piv::SLOT_9A, att.clone(), mgm()),
    );
    let back = step(
        "export certificate from 9A",
        io::piv_export_cert(piv::SLOT_9A),
    );
    assert_eq!(
        back, att,
        "exported certificate should match the imported one"
    );
    step(
        "delete certificate from 9A",
        io::piv_delete_cert(piv::SLOT_9A, mgm()),
    );

    if let Ok(pem) = std::env::var("PICOFORGE_TEST_KEY_PEM") {
        let key = std::fs::read(pem).expect("read test key");
        step(
            "import private key into 9D",
            io::piv_import_key(piv::SLOT_9D, key, mgm()),
        );
    }
    step(
        "move key 9A -> retired 82",
        io::piv_move_key(piv::SLOT_9A, 0x82, mgm()),
    );
    step("delete key in 82", io::piv_delete_key(0x82, mgm()));

    let new_mgm: Vec<u8> = (0u8..24).collect();
    step(
        "change management key",
        io::piv_set_mgm(mgm(), piv::ALGO_AES192, new_mgm.clone(), false),
    );
    step(
        "change management key back",
        io::piv_set_mgm(
            MgmAuth::Key {
                key: new_mgm,
                algo: piv::ALGO_AES192,
            },
            piv::ALGO_AES192,
            DEFAULT_MGM.to_vec(),
            false,
        ),
    );
    step(
        "set retries 5/5",
        io::piv_set_retries(mgm(), "123456".into(), 5, 5),
    );
    step(
        "set retries back 3/3",
        io::piv_set_retries(mgm(), "123456".into(), 3, 3),
    );

    let info = step("read PIV info after changes", io::piv_read_info());
    println!("     {info:?}");
    step("PIV reset", io::piv_reset());
    let info = step("read PIV info after reset", io::piv_read_info());
    println!("     {info:?}");
    step(
        "default PIN works after reset",
        io::piv_change_pin("123456".into(), "123456".into()),
    );
}

/// PicoForge must not reset the card when it lets go of it: a reset ends the
/// session of any other program sharing the reader (GnuPG's scdaemon).
#[test]
fn card_release_keeps_other_sessions() {
    if !enabled() {
        return;
    }
    use crate::hal::transport::pcsc::SharedCard;
    use pcsc::{Context, Scope};
    let ctx = step("establish PC/SC context", Context::establish(Scope::User));
    let mut names = vec![0u8; 2048];
    let reader = step("list readers", ctx.list_readers(&mut names))
        .next()
        .expect("a reader")
        .to_owned();

    // Stand-in for scdaemon: shared connection, OpenPGP selected, user PIN verified.
    // Closed with LeaveCard at the end, so the test doesn't reset the card either.
    let other = step("connect like scdaemon", SharedCard::connect(&ctx, &reader));
    let mut rx = [0u8; 258];
    let send = |apdu: &[u8], rx: &mut [u8; 258]| -> Result<Vec<u8>, pcsc::Error> {
        other.transmit(apdu, rx).map(|r| r.to_vec())
    };
    let select = [
        0x00, 0xA4, 0x04, 0x00, 0x06, 0xD2, 0x76, 0x00, 0x01, 0x24, 0x01,
    ];
    let mut verify = vec![0x00, 0x20, 0x00, 0x82, 0x06];
    verify.extend_from_slice(b"123456");
    assert!(step("select OpenPGP", send(&select, &mut rx)).ends_with(&[0x90, 0x00]));
    assert!(step("verify PIN", send(&verify, &mut rx)).ends_with(&[0x90, 0x00]));

    // PicoForge scans the key, reads its configuration and opens an applet,
    // releasing the card each time.
    step(
        "PicoForge management read",
        rescue::read_management_config(),
    );
    step("PicoForge rescue read", rescue::read_device_details());
    drop(step(
        "PicoForge OpenPGP session",
        crate::hal::transport::ccid::CcidSession::open(&select[5..]),
    ));

    // The other program's connection must survive, with OpenPGP still the
    // selected applet: scdaemon sends its next command without selecting again.
    // Before the fix this failed with SCARD_W_RESET_CARD, and without the
    // re-select it reached the wrong applet; both left gpg broken until
    // scdaemon was restarted.
    let get_data = [0x00, 0xCA, 0x00, 0x6E, 0x00];
    let after = step("other connection still usable", send(&get_data, &mut rx));
    assert!(
        after.ends_with(&[0x90, 0x00]),
        "OpenPGP no longer selected: {:02X?}",
        &after[after.len().saturating_sub(2)..]
    );
}

/// The Setup wizard's PIV step on a factory-fresh applet. PINs follow the
/// r5 PIN rules (no repeats or runs).
#[test]
fn card_setup_wizard_piv() {
    if !enabled() {
        return;
    }
    step("PIV reset to factory state", io::piv_reset());
    let info = step("read PIV info", io::piv_read_info());
    assert!(info.pin.as_ref().is_some_and(|r| r.is_default));
    assert!(info.puk.as_ref().is_some_and(|r| r.is_default));
    step(
        "change PIN from default",
        io::piv_change_pin(piv::DEFAULT_PIN.into(), "482916".into()),
    );
    step(
        "change PUK from default",
        io::piv_change_puk(piv::DEFAULT_PUK.into(), "73915284".into()),
    );
    let info = step("read PIV info after setup", io::piv_read_info());
    assert!(info.pin.as_ref().is_some_and(|r| !r.is_default));
    assert!(info.puk.as_ref().is_some_and(|r| !r.is_default));
    assert!(
        io::piv_change_pin("482916".into(), "121212".into()).is_err(),
        "the firmware's PIN rules must refuse 121212"
    );
    step("PIV reset", io::piv_reset());
}

/// The Setup wizard's GnuPG and details steps.
#[test]
fn card_setup_wizard_openpgp() {
    if !enabled() {
        return;
    }
    step("OpenPGP reset to factory state", io::openpgp_reset());
    step(
        "change user PIN",
        io::openpgp_change_user_pin("123456".into(), "482916".into()),
    );
    step(
        "change admin PIN",
        io::openpgp_change_admin_pin("12345678".into(), "48291673".into()),
    );
    step(
        "set reset code with the new admin PIN",
        io::openpgp_set_reset_code("48291673".into(), "93718264".into()),
    );
    step(
        "set cardholder details",
        io::openpgp_set_cardholder(
            "48291673".into(),
            "Lovelace<<Ada".into(),
            "ada@example.org".into(),
            "https://example.org/ada.asc".into(),
            String::new(),
            0x39,
        ),
    );
    let info = step("read OpenPGP info", io::openpgp_read_info());
    assert_eq!(info.name, "Lovelace<<Ada");
    assert_eq!(info.login, "ada@example.org");
    assert_eq!(info.url, "https://example.org/ada.asc");
    assert_eq!(
        (info.pw1_retries, info.rc_retries, info.pw3_retries),
        (3, 3, 3)
    );
    assert!(
        io::openpgp_change_user_pin("482916".into(), "123456".into()).is_err(),
        "the firmware's PIN rules must refuse 123456"
    );
    step("OpenPGP reset", io::openpgp_reset());
}
