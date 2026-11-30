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
