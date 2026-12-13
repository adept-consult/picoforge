//! View model for the Setup screen: a guided, step-by-step setup of a new key.
//!
//! The wizard covers the things every owner should do once — replace the
//! factory PINs and optionally add their name — and nothing that can brick or
//! wipe a key. PINs typed here stay in memory
//! only for the current run of the wizard and are dropped when it finishes or
//! the key changes; the summary at the end never contains them.

use super::pin_rules::{PinKind, check_new};
use super::text::{
    SETUP_TOUCH_TIMEOUT, button_press_line, cardholder_name, check_key_name, friendly_error,
    needs_touch_timeout, split_cardholder_name,
};
use crate::ui::app::AppModels;
use crate::ui::models::device::{
    AppConfigInput, DeviceEvent, DeviceMethod, DeviceRepo, USB_CAP_OPENPGP, USB_CAP_PIV, openpgp,
    piv,
};
use gpui_kit::component::input::InputState;
use gpui_kit::*;

/// Wizard pages, in order. Pages for applets the key doesn't have are skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Welcome,
    Fido,
    OpenPgp,
    Piv,
    Details,
    Done,
}

impl Step {
    pub fn title(self) -> &'static str {
        match self {
            Step::Welcome => "Set up your security key",
            Step::Fido => "Passkey PIN",
            Step::OpenPgp => "GnuPG PINs",
            Step::Piv => "Smart-card PINs",
            Step::Details => "Your details (optional)",
            Step::Done => "All done",
        }
    }
}

/// Things the summary reports on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    KeyName,
    ButtonPress,
    FidoPin,
    PgpUser,
    PgpAdmin,
    PgpReset,
    PivPin,
    PivPuk,
    Cardholder,
}

/// What we know about the connected key, read when the wizard starts and
/// after every step.
#[derive(Clone, Default)]
pub struct KeyFacts {
    pub serial: Option<String>,
    pub firmware: String,
    /// The name the key gives itself over USB (empty = firmware default).
    pub name: String,
    /// The key's current settings, used to rename it without changing anything
    /// else (a settings write replaces them all). `None` if renaming isn't
    /// possible over this connection.
    pub rename_base: Option<AppConfigInput>,
    pub fido: bool,
    pub fido_pin_set: Option<bool>,
    pub fido_retries: Option<u8>,
    pub fido_min_len: usize,
    pub pgp_available: bool,
    pub pgp: Option<openpgp::PgpInfo>,
    pub piv_available: bool,
    pub piv: Option<piv::PivInfo>,
}

impl KeyFacts {
    pub fn piv_pin_default(&self) -> bool {
        self.piv
            .as_ref()
            .and_then(|p| p.pin.as_ref())
            .is_some_and(|r| r.is_default)
    }
    pub fn piv_puk_default(&self) -> bool {
        self.piv
            .as_ref()
            .and_then(|p| p.puk.as_ref())
            .is_some_and(|r| r.is_default)
    }
    /// The factory management key is in use and not yet replaced.
    pub fn piv_mgm_default(&self) -> bool {
        self.piv
            .as_ref()
            .is_some_and(|p| p.mgm_default && !p.mgm_protected)
    }
}

/// Every text field the wizard shows. Created once per run of the wizard.
pub struct Inputs {
    pub key_name: Entity<InputState>,
    pub fido_current: Entity<InputState>,
    pub fido_new: Entity<InputState>,
    pub fido_confirm: Entity<InputState>,
    pub pgp_user_current: Entity<InputState>,
    pub pgp_user_new: Entity<InputState>,
    pub pgp_user_confirm: Entity<InputState>,
    pub pgp_admin_current: Entity<InputState>,
    pub pgp_admin_new: Entity<InputState>,
    pub pgp_admin_confirm: Entity<InputState>,
    pub pgp_rc_new: Entity<InputState>,
    pub pgp_rc_confirm: Entity<InputState>,
    pub piv_pin_current: Entity<InputState>,
    pub piv_pin_new: Entity<InputState>,
    pub piv_pin_confirm: Entity<InputState>,
    pub piv_puk_current: Entity<InputState>,
    pub piv_puk_new: Entity<InputState>,
    pub piv_puk_confirm: Entity<InputState>,
    pub given_name: Entity<InputState>,
    pub surname: Entity<InputState>,
    pub login: Entity<InputState>,
    pub url: Entity<InputState>,
    pub details_admin: Entity<InputState>,
}

impl Inputs {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        let mut secret = |placeholder: &str| {
            let p = placeholder.to_string();
            cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(p))
        };
        let fido_current = secret("Current passkey PIN");
        let fido_new = secret("New PIN");
        let fido_confirm = secret("New PIN again");
        let pgp_user_current = secret("Current PIN (factory default: 123456)");
        let pgp_user_new = secret("New PIN");
        let pgp_user_confirm = secret("New PIN again");
        let pgp_admin_current = secret("Current admin PIN (factory default: 12345678)");
        let pgp_admin_new = secret("New admin PIN");
        let pgp_admin_confirm = secret("New admin PIN again");
        let pgp_rc_new = secret("New reset code");
        let pgp_rc_confirm = secret("New reset code again");
        let piv_pin_current = secret("Current PIN");
        let piv_pin_new = secret("New PIN");
        let piv_pin_confirm = secret("New PIN again");
        let piv_puk_current = secret("Current PUK");
        let piv_puk_new = secret("New PUK");
        let piv_puk_confirm = secret("New PUK again");
        let details_admin = secret("GnuPG admin PIN");
        let mut plain = |placeholder: &str| {
            let p = placeholder.to_string();
            cx.new(|cx| InputState::new(window, cx).placeholder(p))
        };
        Self {
            key_name: plain("e.g. Primary key, Backup key"),
            fido_current,
            fido_new,
            fido_confirm,
            pgp_user_current,
            pgp_user_new,
            pgp_user_confirm,
            pgp_admin_current,
            pgp_admin_new,
            pgp_admin_confirm,
            pgp_rc_new,
            pgp_rc_confirm,
            piv_pin_current,
            piv_pin_new,
            piv_pin_confirm,
            piv_puk_current,
            piv_puk_new,
            piv_puk_confirm,
            given_name: plain("Given name"),
            surname: plain("Family name"),
            login: plain("Login name (e.g. your email address)"),
            url: plain("https://… where your public key can be downloaded"),
            details_admin,
        }
    }
}

/// One change to make on the key, run in the background.
struct Op {
    item: Item,
    label: &'static str,
    run: Box<dyn FnOnce() -> Result<(), String> + Send>,
}

impl Op {
    fn new(
        item: Item,
        label: &'static str,
        run: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Self {
        Self {
            item,
            label,
            run: Box::new(run),
        }
    }
}

pub enum SetupEvent {
    /// Show the full set of PicoForge tools.
    ShowAdvanced,
    Notification(String),
}

impl EventEmitter<SetupEvent> for SetupViewModel {}

pub struct SetupViewModel {
    pub(super) device: Entity<DeviceRepo>,
    pub(super) step: Step,
    pub(super) facts: Option<KeyFacts>,
    pub(super) reading: bool,
    pub(super) busy: bool,
    /// Why the last attempt on this page failed.
    pub(super) error: Option<String>,
    /// The key's own error text behind `error`, for "Copy".
    pub(super) error_detail: Option<String>,
    pub(super) inputs: Inputs,
    /// What changed during this run of the wizard.
    pub(super) changed: Vec<Item>,
    /// Admin PIN proven correct (or set) during this run, so the details page
    /// doesn't have to ask for it again. Dropped when the wizard ends.
    admin_pin: Option<String>,
    /// The name being given to the key on the first page.
    pending_name: Option<String>,
    /// The Welcome write also turns on "press the button to confirm".
    pending_button: bool,
    /// Bumped on every restart so the pages' scroll positions start fresh.
    pub(super) run: u32,
    _read_task: Option<Task<()>>,
    _op_task: Option<Task<()>>,
}

impl SetupViewModel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, models: &AppModels) -> Self {
        let device = models.device.clone();
        cx.subscribe(&device, |this: &mut Self, _, _: &DeviceEvent, cx| {
            // Start over (and forget anything typed) if the key was unplugged
            // or a different key was selected. Repo events also fire after our
            // own writes, so compare serials rather than trusting a flag.
            let current = Self::current_serial(&this.device, cx);
            let started_with = this.facts.as_ref().and_then(|f| f.serial.clone());
            let other_key =
                current.is_none() || (started_with.is_some() && current != started_with);
            if other_key && (this.step != Step::Welcome || this.facts.is_some()) {
                this.step = Step::Welcome;
                this.changed.clear();
                this.error = None;
                this.error_detail = None;
                this.admin_pin = None;
                this.facts = None;
            }
            if this.step == Step::Welcome || this.facts.is_none() {
                this.read_facts(cx);
            }
            cx.notify();
        })
        .detach();
        let mut this = Self {
            device,
            step: Step::Welcome,
            facts: None,
            reading: false,
            busy: false,
            error: None,
            error_detail: None,
            inputs: Inputs::new(window, cx),
            changed: Vec::new(),
            admin_pin: None,
            pending_name: None,
            pending_button: false,
            run: 0,
            _read_task: None,
            _op_task: None,
        };
        this.read_facts(cx);
        this
    }

    // ── Reading the key ─────────────────────────────────────────────────────

    /// Serial of the key in use: the selected FIDO key, else the card's own.
    fn current_serial(device: &Entity<DeviceRepo>, cx: &App) -> Option<String> {
        let repo = device.read(cx);
        let status = repo.status.as_ref()?;
        repo.selected_key_serial
            .clone()
            .or_else(|| Some(status.info.serial.clone()).filter(|s| !s.is_empty()))
    }

    pub(super) fn key_present(&self, cx: &App) -> bool {
        self.device.read(cx).status.is_some()
    }

    fn read_facts(&mut self, cx: &mut Context<Self>) {
        if self.reading {
            return;
        }
        let repo = self.device.read(cx);
        let Some(status) = repo.status.as_ref() else {
            self.facts = None;
            return;
        };
        let ccid = repo.ccid_on();
        let pgp_available =
            ccid && repo.openpgp_features().is_some() && repo.applet_enabled(USB_CAP_OPENPGP);
        let piv_available =
            ccid && repo.piv_features().is_some() && repo.applet_enabled(USB_CAP_PIV);
        let fido_info = repo.fido_info.clone();
        let c = &status.config;
        // Renaming goes through the smart-card (Rescue) channel, which
        // rewrites every setting at once, so start from the current ones.
        // A VID:PID the key doesn't override reads back empty; leave it out
        // so the key keeps using its built-in one.
        let has_ids = !c.vid.is_empty() && !c.pid.is_empty();
        // Options read back as all-off when the key never stored any; writing
        // that back would turn "power cycle on reset" off, so leave them out
        // and let the key keep its defaults.
        let opts_read = c.led_dimmable || c.power_cycle_on_reset || c.led_steady;
        let rename_base = (status.method == DeviceMethod::Rescue).then(|| AppConfigInput {
            vid: has_ids.then(|| c.vid.clone()),
            pid: has_ids.then(|| c.pid.clone()),
            product_name: None,
            manufacturer_name: Some(c.manufacturer_name.clone()),
            led_gpio: c.led_gpio,
            led_brightness: c.led_brightness,
            touch_timeout: c.touch_timeout,
            led_driver: c.led_driver,
            led_dimmable: opts_read.then_some(c.led_dimmable),
            power_cycle_on_reset: opts_read.then_some(c.power_cycle_on_reset),
            led_steady: opts_read.then_some(c.led_steady),
            enable_secp256k1: None,
            raw_curves_mask: c.raw_curves_mask,
            led_order: c.led_order,
            enabled_usb_itf: c.enabled_usb_itf,
            led_num: c.led_num,
        });
        let mut base = KeyFacts {
            serial: Self::current_serial(&self.device, cx),
            firmware: status.info.firmware_version.clone(),
            name: c.product_name.clone(),
            rename_base,
            fido: fido_info.is_some(),
            fido_pin_set: fido_info
                .as_ref()
                .and_then(|i| i.options.get("clientPin").copied()),
            fido_retries: None,
            fido_min_len: fido_info
                .as_ref()
                .map(|i| i.min_pin_length.clamp(0, 63) as usize)
                .unwrap_or(0),
            pgp_available,
            pgp: None,
            piv_available,
            piv: None,
        };
        self.reading = true;
        cx.notify();
        let weak = cx.entity().downgrade();
        self._read_task = Some(cx.spawn(async move |_, cx| {
            let fido = base.fido;
            let (retries, pgp, piv) = cx
                .background_executor()
                .spawn(async move {
                    let retries = if fido {
                        DeviceRepo::fido_pin_retries_blocking().ok()
                    } else {
                        None
                    };
                    let pgp = if pgp_available {
                        DeviceRepo::openpgp_read_info_blocking().ok()
                    } else {
                        None
                    };
                    let piv = if piv_available {
                        DeviceRepo::piv_read_info_blocking().ok()
                    } else {
                        None
                    };
                    (retries, pgp, piv)
                })
                .await;
            base.fido_retries = retries;
            base.pgp = pgp;
            base.piv = piv;
            let _ = weak.update(cx, |this, cx| {
                this.reading = false;
                this.facts = Some(base);
                cx.notify();
            });
        }));
    }

    /// Re-read the FIDO info held by the repo (PIN set / min length) and our facts.
    fn refresh_after_change(&mut self, cx: &mut Context<Self>) {
        self.device.update(cx, |repo, cx| repo.update_fido_info(cx));
        self.read_facts(cx);
    }

    // ── Navigation ──────────────────────────────────────────────────────────

    /// The pages this key needs, in order.
    pub(super) fn steps(&self) -> Vec<Step> {
        let mut v = vec![Step::Welcome];
        if let Some(f) = &self.facts {
            if f.fido {
                v.push(Step::Fido);
            }
            if f.pgp_available {
                v.push(Step::OpenPgp);
            }
            if f.piv_available {
                v.push(Step::Piv);
            }
            if f.pgp_available {
                v.push(Step::Details);
            }
        }
        v.push(Step::Done);
        v
    }

    fn neighbour(&self, delta: isize) -> Step {
        let steps = self.steps();
        let i = steps.iter().position(|s| *s == self.step).unwrap_or(0) as isize;
        let j = (i + delta).clamp(0, steps.len() as isize - 1) as usize;
        steps[j]
    }

    fn go_to(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.error = None;
        self.error_detail = None;
        if step == Step::Details {
            self.prefill_details_now(window, cx);
        }
        if step == Step::Done {
            // The summary is built from `changed` and fresh facts; secrets go now.
            self.admin_pin = None;
        }
        cx.notify();
    }

    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let s = self.neighbour(-1);
        self.go_to(s, window, cx);
    }

    pub(super) fn skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let s = self.neighbour(1);
        self.go_to(s, window, cx);
    }

    /// Start over for another key (or the same one), with empty fields.
    pub(super) fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs = Inputs::new(window, cx);
        self.changed.clear();
        self.admin_pin = None;
        self.pending_name = None;
        self.pending_button = false;
        self.step = Step::Welcome;
        self.error = None;
        self.error_detail = None;
        self.run += 1;
        self.read_facts(cx);
        cx.notify();
    }

    /// The admin PIN was proven or set earlier in this run.
    pub(super) fn has_admin_pin(&self) -> bool {
        self.admin_pin.is_some()
    }

    pub(super) fn show_advanced(&mut self, cx: &mut Context<Self>) {
        cx.emit(SetupEvent::ShowAdvanced);
    }

    /// The Continue button: check what was typed, then make the changes.
    pub(super) fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.error = None;
        self.error_detail = None;
        let planned = match self.step {
            Step::Welcome => {
                if self.facts.is_none() {
                    return;
                }
                self.changed.clear();
                self.plan_key_settings(cx)
            }
            Step::Fido => self.plan_fido(cx),
            Step::OpenPgp => self.plan_pgp(cx),
            Step::Piv => self.plan_piv(cx),
            Step::Details => self.plan_details(cx),
            Step::Done => return,
        };
        match planned {
            Err(msg) => {
                self.error = Some(msg);
                cx.notify();
            }
            Ok(ops) if ops.is_empty() => self.skip(window, cx),
            Ok(ops) => self.run_ops(ops, window, cx),
        }
    }

    // ── Planning each page ──────────────────────────────────────────────────

    fn text(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).text().to_string()
    }

    /// The Welcome page's one settings write: the new name, and the touch
    /// timeout if the key doesn't ask for a button press yet. Both go in a
    /// single write so the key asks for one press, not two.
    fn plan_key_settings(&mut self, cx: &App) -> Result<Vec<Op>, String> {
        let name = Self::text(&self.inputs.key_name, cx).trim().to_string();
        let facts = self.facts.clone().unwrap_or_default();
        let rename = !name.is_empty() && name != facts.name;
        let Some(mut cfg) = facts.rename_base else {
            if rename {
                return Err(
                    "This key can't be renamed over this connection. Use Advanced tools → Configuration."
                        .into(),
                );
            }
            return Ok(vec![]);
        };
        let button = needs_touch_timeout(cfg.touch_timeout);
        if !rename && !button {
            return Ok(vec![]);
        }
        if rename {
            check_key_name(&name)?;
            cfg.product_name = Some(name.clone());
            self.pending_name = Some(name);
        } else if !facts.name.is_empty() {
            // A settings write replaces them all: keep the current name.
            cfg.product_name = Some(facts.name.clone());
        }
        if button {
            cfg.touch_timeout = Some(SETUP_TOUCH_TIMEOUT);
        }
        self.pending_button = button;
        let (item, label) = if rename {
            (Item::KeyName, "Key name")
        } else {
            (Item::ButtonPress, "Button press")
        };
        Ok(vec![Op::new(item, label, move || {
            DeviceRepo::write_all_config_blocking(DeviceMethod::Rescue, Some(cfg), None, None, None)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })])
    }

    fn plan_fido(&mut self, cx: &App) -> Result<Vec<Op>, String> {
        let i = &self.inputs;
        let new = Self::text(&i.fido_new, cx);
        let confirm = Self::text(&i.fido_confirm, cx);
        if new.is_empty() && confirm.is_empty() {
            return Ok(vec![]);
        }
        check_new(PinKind::Fido, &new, &confirm)?;
        let facts = self.facts.clone().unwrap_or_default();
        if facts.fido_min_len > new.len() {
            return Err(format!(
                "This key requires a passkey PIN of at least {} characters.",
                facts.fido_min_len
            ));
        }
        let current = if facts.fido_pin_set == Some(true) {
            let c = Self::text(&i.fido_current, cx);
            if c.is_empty() {
                return Err("Enter your current passkey PIN.".into());
            }
            Some(c)
        } else {
            None
        };
        Ok(vec![Op::new(Item::FidoPin, "Passkey PIN", move || {
            DeviceRepo::change_fido_pin_blocking(current, new).map(|_| ())
        })])
    }

    fn plan_pgp(&mut self, cx: &App) -> Result<Vec<Op>, String> {
        let i = &self.inputs;
        let user_cur = Self::text(&i.pgp_user_current, cx);
        let user_new = Self::text(&i.pgp_user_new, cx);
        let user_conf = Self::text(&i.pgp_user_confirm, cx);
        let adm_cur = Self::text(&i.pgp_admin_current, cx);
        let adm_new = Self::text(&i.pgp_admin_new, cx);
        let adm_conf = Self::text(&i.pgp_admin_confirm, cx);
        let rc_new = Self::text(&i.pgp_rc_new, cx);
        let rc_conf = Self::text(&i.pgp_rc_confirm, cx);

        let want_user = !(user_new.is_empty() && user_conf.is_empty());
        let want_admin = !(adm_new.is_empty() && adm_conf.is_empty());
        let want_rc = !(rc_new.is_empty() && rc_conf.is_empty());
        let mut ops = Vec::new();

        if want_user {
            check_new(PinKind::PgpUser, &user_new, &user_conf)?;
            if user_cur.is_empty() {
                return Err(
                    "Enter the current GnuPG PIN (123456 if you've never changed it).".into(),
                );
            }
            let (c, n) = (user_cur.clone(), user_new.clone());
            ops.push(Op::new(Item::PgpUser, "GnuPG PIN", move || {
                DeviceRepo::openpgp_change_user_pin_blocking(c, n).map_err(|e| e.to_string())
            }));
        }
        if want_admin {
            check_new(PinKind::PgpAdmin, &adm_new, &adm_conf)?;
            if adm_cur.is_empty() {
                return Err(
                    "Enter the current admin PIN (12345678 if you've never changed it).".into(),
                );
            }
            let (c, n) = (adm_cur.clone(), adm_new.clone());
            ops.push(Op::new(Item::PgpAdmin, "GnuPG admin PIN", move || {
                DeviceRepo::openpgp_change_admin_pin_blocking(c, n).map_err(|e| e.to_string())
            }));
        }
        if want_rc {
            check_new(PinKind::PgpResetCode, &rc_new, &rc_conf)?;
            let admin = if want_admin {
                adm_new.clone()
            } else if !adm_cur.is_empty() {
                adm_cur.clone()
            } else {
                return Err("Enter the current admin PIN to set a reset code.".into());
            };
            let n = rc_new.clone();
            ops.push(Op::new(Item::PgpReset, "Reset code", move || {
                DeviceRepo::openpgp_set_reset_code_blocking(admin, n).map_err(|e| e.to_string())
            }));
        }
        // Remember the admin PIN for the details page if this page will prove it.
        if want_admin {
            self.admin_pin = Some(adm_new);
        } else if want_rc {
            self.admin_pin = Some(adm_cur);
        }
        Ok(ops)
    }

    fn plan_piv(&mut self, cx: &App) -> Result<Vec<Op>, String> {
        let facts = self.facts.clone().unwrap_or_default();
        let i = &self.inputs;
        let pin_cur = if facts.piv_pin_default() {
            piv::DEFAULT_PIN.to_string()
        } else {
            Self::text(&i.piv_pin_current, cx)
        };
        let pin_new = Self::text(&i.piv_pin_new, cx);
        let pin_conf = Self::text(&i.piv_pin_confirm, cx);
        let puk_cur = if facts.piv_puk_default() {
            piv::DEFAULT_PUK.to_string()
        } else {
            Self::text(&i.piv_puk_current, cx)
        };
        let puk_new = Self::text(&i.piv_puk_new, cx);
        let puk_conf = Self::text(&i.piv_puk_confirm, cx);

        let want_pin = !(pin_new.is_empty() && pin_conf.is_empty());
        let want_puk = !(puk_new.is_empty() && puk_conf.is_empty());
        let mut ops = Vec::new();

        if want_pin {
            check_new(PinKind::PivPin, &pin_new, &pin_conf)?;
            if pin_cur.is_empty() {
                return Err("Enter the current smart-card PIN.".into());
            }
            let (c, n) = (pin_cur.clone(), pin_new.clone());
            ops.push(Op::new(Item::PivPin, "Smart-card PIN", move || {
                DeviceRepo::piv_change_pin_blocking(c, n).map_err(|e| e.to_string())
            }));
        }
        if want_puk {
            check_new(PinKind::PivPuk, &puk_new, &puk_conf)?;
            if puk_cur.is_empty() {
                return Err("Enter the current smart-card PUK.".into());
            }
            let (c, n) = (puk_cur, puk_new);
            ops.push(Op::new(Item::PivPuk, "Smart-card PUK", move || {
                DeviceRepo::piv_change_puk_blocking(c, n).map_err(|e| e.to_string())
            }));
        }
        Ok(ops)
    }

    fn plan_details(&mut self, cx: &App) -> Result<Vec<Op>, String> {
        let i = &self.inputs;
        let given = Self::text(&i.given_name, cx).trim().to_string();
        let surname = Self::text(&i.surname, cx).trim().to_string();
        let login = Self::text(&i.login, cx).trim().to_string();
        let url = Self::text(&i.url, cx).trim().to_string();
        let existing = self.facts.as_ref().and_then(|f| f.pgp.clone());
        // Nothing typed and nothing on the card yet: treat as skip.
        let name = cardholder_name(&given, &surname);
        if let Some(p) = &existing
            && p.name == name
            && p.login == login
            && p.url == url
        {
            return Ok(vec![]);
        }
        if existing.is_none() && name.is_empty() && login.is_empty() && url.is_empty() {
            return Ok(vec![]);
        }
        if name.len() > 39 {
            return Err("The name is too long for the card (39 characters at most).".into());
        }
        if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("The public key address should start with https://".into());
        }
        let admin = match &self.admin_pin {
            Some(a) => a.clone(),
            None => {
                let a = Self::text(&i.details_admin, cx);
                if a.is_empty() {
                    return Err(
                        "Enter the GnuPG admin PIN (12345678 if you've never changed it).".into(),
                    );
                }
                a
            }
        };
        let (lang, sex) = existing
            .map(|p| (p.lang, if p.sex == 0 { 0x39 } else { p.sex }))
            .unwrap_or((String::new(), 0x39));
        Ok(vec![Op::new(Item::Cardholder, "Your details", move || {
            DeviceRepo::openpgp_set_cardholder_blocking(admin, name, login, url, lang, sex)
                .map_err(|e| e.to_string())
        })])
    }

    /// Fill the details page with what's already on the card.
    fn prefill_details_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.facts.as_ref().and_then(|f| f.pgp.clone()) else {
            return;
        };
        let (given, surname) = split_cardholder_name(&p.name);
        let i = &self.inputs;
        for (input, value) in [
            (&i.given_name, given),
            (&i.surname, surname),
            (&i.login, p.login.clone()),
            (&i.url, p.url.clone()),
        ] {
            input.update(cx, |st, cx| st.set_value(value, window, cx));
        }
    }

    // ── Running the changes ─────────────────────────────────────────────────

    fn run_ops(&mut self, ops: Vec<Op>, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        cx.notify();
        self._op_task = Some(cx.spawn_in(window, async move |this, cx| {
            let labels: Vec<(Item, &'static str)> = ops.iter().map(|o| (o.item, o.label)).collect();
            let (done, failure) = cx
                .background_executor()
                .spawn(async move {
                    let mut done = Vec::new();
                    for op in ops {
                        let label = op.label;
                        match (op.run)() {
                            Ok(()) => done.push(op.item),
                            Err(e) => return (done, Some((label, e))),
                        }
                    }
                    (done, None)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                let mut done_items = done.clone();
                if this.pending_button && done.contains(&Item::KeyName) {
                    done_items.push(Item::ButtonPress);
                }
                for item in &done_items {
                    if !this.changed.contains(item) {
                        this.changed.push(*item);
                    }
                }
                match failure {
                    None => {
                        let next = this.neighbour(1);
                        this.go_to(next, window, cx);
                    }
                    Some((label, e)) => {
                        // Forget a remembered admin PIN that may be wrong.
                        if label != "Your details" {
                            this.admin_pin = None;
                        }
                        let ok: Vec<&str> = labels
                            .iter()
                            .filter(|(it, _)| done.contains(it))
                            .map(|(_, l)| *l)
                            .collect();
                        let mut msg = String::new();
                        if !ok.is_empty() {
                            msg.push_str(&format!("Saved: {}. ", ok.join(", ")));
                        }
                        let why = if (label == "Key name" || label == "Button press")
                            && e.contains("Conditions of use not satisfied")
                        {
                            "the key wasn't confirmed. Press the button on the key when it \
                             starts flashing, then try again."
                                .to_string()
                        } else {
                            friendly_error(&e)
                        };
                        msg.push_str(&format!("{label}: {why}"));
                        this.error_detail = (why != e).then(|| e.clone());
                        this.error = Some(msg);
                    }
                }
                this.refresh_after_change(cx);
                cx.notify();
            });
        }));
    }

    // ── Summary ─────────────────────────────────────────────────────────────

    /// One line per item: (heading, what happened, needs attention).
    pub(super) fn summary(&self) -> Vec<(String, String, bool)> {
        let f = self.facts.clone().unwrap_or_default();
        let did = |it: Item| self.changed.contains(&it);
        let mut out = Vec::new();
        if did(Item::KeyName)
            && let Some(name) = &self.pending_name
        {
            out.push((
                "Key name".into(),
                format!("\"{name}\". Shown after you unplug the key and plug it back in."),
                false,
            ));
        } else if f.rename_base.is_some() {
            let shown = if f.name.is_empty() {
                "the default name".to_string()
            } else {
                format!("\"{}\"", f.name)
            };
            out.push(("Key name".into(), format!("Not changed; {shown}."), false));
        }
        if did(Item::ButtonPress) {
            out.push((
                "Button press".into(),
                format!(
                    "Turned on. The key now waits up to {SETUP_TOUCH_TIMEOUT} seconds for you to \
                     press its button before it signs in or makes a passkey."
                ),
                false,
            ));
        } else if let Some(base) = &f.rename_base {
            out.push(button_press_line(base.touch_timeout));
        }
        if f.fido {
            let (text, warn) = if did(Item::FidoPin) {
                ("Changed today.".to_string(), false)
            } else if f.fido_pin_set == Some(true) {
                ("Already set; not changed.".to_string(), false)
            } else {
                (
                    "Not set. Websites will ask you to create one the first time you use the key."
                        .to_string(),
                    true,
                )
            };
            out.push(("Passkey PIN".into(), text, warn));
        }
        if f.pgp_available {
            for (item, name, default) in [
                (Item::PgpUser, "GnuPG PIN", "123456"),
                (Item::PgpAdmin, "GnuPG admin PIN", "12345678"),
            ] {
                let (text, warn) = if did(item) {
                    ("Changed today.".to_string(), false)
                } else {
                    (
                        format!("Not changed. If you've never changed it, it is still {default}."),
                        true,
                    )
                };
                out.push((name.into(), text, warn));
            }
            out.push((
                "Reset code".into(),
                if did(Item::PgpReset) {
                    "Set today.".into()
                } else {
                    "Not set today.".into()
                },
                false,
            ));
            if did(Item::Cardholder) {
                out.push(("Your details".into(), "Saved on the key.".into(), false));
            }
        }
        if f.piv_available {
            let pin_text = if did(Item::PivPin) {
                ("Changed today.".to_string(), false)
            } else if f.piv_pin_default() {
                ("Still the factory default (123456).".to_string(), true)
            } else {
                (
                    "Already changed before; not changed today.".to_string(),
                    false,
                )
            };
            out.push(("Smart-card PIN".into(), pin_text.0, pin_text.1));
            let puk_text = if did(Item::PivPuk) {
                ("Changed today.".to_string(), false)
            } else if f.piv_puk_default() {
                ("Still the factory default (12345678).".to_string(), true)
            } else {
                (
                    "Already changed before; not changed today.".to_string(),
                    false,
                )
            };
            out.push(("Smart-card PUK".into(), puk_text.0, puk_text.1));
            if f.piv_mgm_default() {
                out.push((
                    "Management key".into(),
                    "Factory default. It only matters if you load your own PIV keys or certificates; change it under Advanced tools → PIV and keep the new key safe.".into(),
                    false,
                ));
            }
        }
        out
    }

    /// The text copied to the clipboard: the summary plus how to recover.
    pub(super) fn summary_text(&self) -> String {
        let f = self.facts.clone().unwrap_or_default();
        let mut s = String::from("Security key setup summary\n");
        let name = if self.changed.contains(&Item::KeyName) {
            self.pending_name.clone().unwrap_or_default()
        } else {
            f.name.clone()
        };
        if !name.is_empty() {
            s.push_str(&format!("Key name: {name}\n"));
        }
        if let Some(serial) = &f.serial {
            s.push_str(&format!("Key serial: {serial}\n"));
        }
        s.push_str(&format!("Firmware: {}\n\n", f.firmware));
        for (h, t, warn) in self.summary() {
            s.push_str(&format!("{}{h}: {t}\n", if warn { "! " } else { "" }));
        }
        s.push_str("\nIf a PIN gets blocked\n");
        for (h, t) in recovery_notes(&f) {
            s.push_str(&format!("- {h}: {t}\n"));
        }
        s.push_str("\nThis summary never contains your PINs. Keep them somewhere safe.\n");
        s
    }

    /// The error box's text for the clipboard: what was shown, plus the key's
    /// own wording when that was replaced by a plainer explanation.
    pub(super) fn error_text(&self) -> Option<String> {
        let shown = self.error.clone()?;
        Some(match &self.error_detail {
            Some(d) => format!("{shown}\nDetails: {d}"),
            None => shown,
        })
    }

    pub(super) fn copy_error(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = self.error_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(t));
            cx.emit(SetupEvent::Notification("Copied to the clipboard.".into()));
        }
    }

    pub(super) fn copy_summary(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.summary_text()));
        cx.emit(SetupEvent::Notification(
            "Summary copied to the clipboard.".into(),
        ));
    }
}

/// How to get back in when each PIN is blocked, for the keys this key has.
pub(super) fn recovery_notes(f: &KeyFacts) -> Vec<(&'static str, &'static str)> {
    let mut v = Vec::new();
    if f.fido {
        v.push((
            "Passkey PIN (8 tries)",
            "After 3 wrong tries in a row, unplug and replug the key. When all tries are used, the only way back is a FIDO reset, which deletes every passkey on the key.",
        ));
    }
    if f.pgp_available {
        v.push((
            "GnuPG PIN (3 tries)",
            "Unblock it with the admin PIN or the reset code: gpg --card-edit, then admin, then passwd.",
        ));
        v.push((
            "GnuPG admin PIN (3 tries)",
            "If it is blocked, OpenPGP has to be reset, which deletes the GnuPG keys on the card.",
        ));
    }
    if f.piv_available {
        v.push((
            "Smart-card PIN (3 tries)",
            "Unblock it with the PUK: yubico-piv-tool -a unblock-pin.",
        ));
        v.push((
            "Smart-card PUK (3 tries)",
            "If both the PIN and the PUK are blocked, PIV has to be reset, which deletes the PIV keys and certificates.",
        ));
    }
    v
}
