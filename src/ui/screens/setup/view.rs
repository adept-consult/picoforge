//! Setup screen rendering: one page per step, plain language throughout.

use super::text::{button_press_status, pgp_pin_status};
use super::view_model::{SetupViewModel, Step, recovery_notes};
use crate::ui::components::page_view::PageView;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, StyledExt, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

const WARN: u32 = 0xf59e0b;
const OK: u32 = 0x22c55e;
const ERR: u32 = 0xef4444;

fn para(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(text.into())
}

fn field(label: &'static str, input: &Entity<InputState>) -> Div {
    v_flex()
        .gap_1()
        .child(div().text_sm().font_medium().child(label))
        .child(Input::new(input))
}

fn section(title: &'static str, intro: impl Into<SharedString>, theme: &Theme) -> Div {
    v_flex()
        .w_full()
        .gap_3()
        .p_5()
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .rounded_xl()
        .child(div().font_semibold().child(title))
        .child(para(intro, theme))
}

/// A status row: coloured dot, heading, text.
fn status_row(heading: String, text: String, warn: bool, theme: &Theme) -> Div {
    h_flex()
        .gap_3()
        .items_start()
        .child(
            Icon::default()
                .path(if warn {
                    "icons/triangle-alert.svg"
                } else {
                    "icons/circle-check.svg"
                })
                .text_color(rgb(if warn { WARN } else { OK })),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_sm().font_medium().child(heading))
                .child(para(text, theme)),
        )
}

/// A status row for facts that are neither good nor bad: neutral info icon.
fn info_row(heading: String, text: String, theme: &Theme) -> Div {
    h_flex()
        .gap_3()
        .items_start()
        .child(
            Icon::default()
                .path("icons/info.svg")
                .text_color(theme.muted_foreground),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_sm().font_medium().child(heading))
                .child(para(text, theme)),
        )
}

impl SetupViewModel {
    fn progress(&self, theme: &Theme) -> Div {
        let steps: Vec<Step> = self
            .steps()
            .into_iter()
            .filter(|s| !matches!(s, Step::Welcome | Step::Done))
            .collect();
        let current = steps.iter().position(|s| *s == self.step);
        let mut row = h_flex().gap_2().items_center();
        for (i, s) in steps.iter().enumerate() {
            let active = Some(i) == current;
            let done = current.is_some_and(|c| i < c) || self.step == Step::Done;
            row = row.child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_xs()
                    .border_1()
                    .border_color(if active {
                        theme.foreground
                    } else {
                        theme.border
                    })
                    .text_color(if active || done {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .child(format!("{}. {}", i + 1, s.title())),
            );
        }
        row.flex_wrap()
    }

    fn welcome(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        if !self.key_present(cx) {
            return section(
                "Plug in your security key",
                "Connect the key to a USB port. It will appear here automatically. If it doesn't, \
                 check that the pcscd service is running and press Refresh in the sidebar.",
                theme,
            );
        }
        let mut col = v_flex().gap_4();
        col = col.child(para(
            "This walks you through replacing the factory PINs on your key, one step at a time. \
             You can skip any step and come back later. Nothing on this screen erases keys or \
             changes the firmware.",
            theme,
        ));
        let Some(f) = self.facts.clone() else {
            return col.child(para("Checking your key…", theme));
        };
        let current_name = if f.name.is_empty() {
            "default name".to_string()
        } else {
            format!("\"{}\"", f.name)
        };
        let mut card = section(
            "Your key",
            format!(
                "{current_name} · serial {} · firmware {}",
                f.serial.clone().unwrap_or_else(|| "unknown".into()),
                f.firmware
            ),
            theme,
        );
        if f.rename_base.is_some() {
            card = card
                .child(field("Name this key (optional)", &self.inputs.key_name))
                .child(para(
                    "A name like \"Primary key\" or \"Backup key\" tells your keys apart in \
                     PicoForge and in your computer's device lists. Up to 31 characters. Saving \
                     a new name asks you to press the button on the key, and it shows after you \
                     unplug the key and plug it back in.",
                    theme,
                ));
        }
        if let Some(base) = &f.rename_base {
            let (t, w) = button_press_status(base.touch_timeout);
            card = card.child(status_row("Button press".into(), t, w, theme));
        }
        if f.fido {
            let (t, w) = match (f.fido_pin_set, f.fido_retries) {
                (Some(true), Some(n)) => (format!("Set ({n} tries left)"), n < 8),
                (Some(true), None) => ("Set".to_string(), false),
                _ => ("Not set".to_string(), true),
            };
            card = card.child(status_row("Passkey PIN".into(), t, w, theme));
        }
        if f.pgp_available {
            // A tick here read as "PINs are set", but OpenPGP cards can't say
            // whether a PIN still has its factory value. Only lost tries are a
            // real warning; otherwise show the facts with a neutral icon.
            card = card.child(match &f.pgp {
                None => status_row(
                    "GnuPG PINs".into(),
                    "Couldn't read the GnuPG part of the key.".into(),
                    true,
                    theme,
                ),
                Some(p) => {
                    let text = pgp_pin_status(p);
                    if p.pw1_retries < 3 || p.pw3_retries < 3 {
                        status_row("GnuPG PINs".into(), text, true, theme)
                    } else {
                        info_row("GnuPG PINs".into(), text, theme)
                    }
                }
            });
        }
        if f.piv_available {
            let pin = if f.piv_pin_default() {
                "factory default"
            } else {
                "changed"
            };
            let puk = if f.piv_puk_default() {
                "factory default"
            } else {
                "changed"
            };
            card = card.child(status_row(
                "Smart-card (PIV)".into(),
                format!("PIN: {pin} · PUK: {puk}"),
                f.piv_pin_default() || f.piv_puk_default(),
                theme,
            ));
        }
        col.child(card)
    }

    fn fido_page(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let f = self.facts.clone().unwrap_or_default();
        let i = &self.inputs;
        let mut s = section(
            "Passkey PIN",
            "Websites and apps ask for this PIN when you sign in with the key. Use at least 6 \
             characters; letters and spaces are allowed. Avoid repeats (111111) and runs (123456).",
            theme,
        );
        if f.fido_pin_set == Some(true) {
            let tries = f
                .fido_retries
                .map(|n| format!(" You have {n} tries left."))
                .unwrap_or_default();
            s = s
                .child(para(
                    format!("This key already has a passkey PIN.{tries}"),
                    theme,
                ))
                .child(field("Current PIN", &i.fido_current));
        } else {
            s = s.child(para(
                "This key doesn't have a passkey PIN yet. Choose one now.",
                theme,
            ));
        }
        s.child(field("New PIN", &i.fido_new))
            .child(field("Type it again", &i.fido_confirm))
            .child(para(
                "To keep the current PIN, choose Skip this step.",
                theme,
            ))
    }

    fn pgp_page(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let i = &self.inputs;
        let (pw1, pw3) = self
            .facts
            .as_ref()
            .and_then(|f| f.pgp.as_ref())
            .map(|p| (p.pw1_retries, p.pw3_retries))
            .unwrap_or((3, 3));
        v_flex()
            .gap_4()
            .child(para(
                "GnuPG uses these when you sign, decrypt or log in over SSH with keys stored on \
                 the card. Fill in the parts you want to change and leave the rest empty.",
                theme,
            ))
            .child(
                section(
                    "PIN",
                    format!(
                        "Asked for every time GnuPG uses the card. At least 6 characters. \
                         {pw1} tries left."
                    ),
                    theme,
                )
                .child(field("Current PIN", &i.pgp_user_current))
                .child(field("New PIN", &i.pgp_user_new))
                .child(field("Type it again", &i.pgp_user_confirm)),
            )
            .child(
                section(
                    "Admin PIN",
                    format!(
                        "Needed to load keys, change card settings and unblock the PIN. At least \
                         8 characters. {pw3} tries left — if they run out, the GnuPG keys on the \
                         card have to be wiped."
                    ),
                    theme,
                )
                .child(field("Current admin PIN", &i.pgp_admin_current))
                .child(field("New admin PIN", &i.pgp_admin_new))
                .child(field("Type it again", &i.pgp_admin_confirm)),
            )
            .child(
                section(
                    "Reset code (optional)",
                    "Lets you unblock the PIN without the admin PIN. At least 8 characters. \
                     Uses the admin PIN above.",
                    theme,
                )
                .child(field("New reset code", &i.pgp_rc_new))
                .child(field("Type it again", &i.pgp_rc_confirm)),
            )
    }

    fn piv_page(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let f = self.facts.clone().unwrap_or_default();
        let i = &self.inputs;
        let mut pin = section(
            "PIN",
            "Asked for when the card is used to log in or sign (for example SSH through \
             PKCS#11, or smart-card login). 6 to 8 characters.",
            theme,
        );
        if f.piv_pin_default() {
            pin = pin.child(status_row(
                "Currently the factory default".into(),
                "You don't need to type the current PIN.".into(),
                true,
                theme,
            ));
        } else {
            pin = pin.child(field("Current PIN", &i.piv_pin_current));
        }
        pin = pin
            .child(field("New PIN", &i.piv_pin_new))
            .child(field("Type it again", &i.piv_pin_confirm));

        let mut puk = section(
            "PUK",
            "Unblocks the PIN if it is entered wrong too many times. 6 to 8 characters. Anyone \
             who knows the factory PUK can reset a blocked PIN, so change it.",
            theme,
        );
        if f.piv_puk_default() {
            puk = puk.child(status_row(
                "Currently the factory default".into(),
                "You don't need to type the current PUK.".into(),
                true,
                theme,
            ));
        } else {
            puk = puk.child(field("Current PUK", &i.piv_puk_current));
        }
        puk = puk
            .child(field("New PUK", &i.piv_puk_new))
            .child(field("Type it again", &i.piv_puk_confirm));

        v_flex().gap_4().child(pin).child(puk)
    }

    fn details_page(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let i = &self.inputs;
        let mut s = section(
            "Shown by GnuPG",
            "These are stored on the card and shown by gpg --card-status. All of them are \
             optional. If you publish your public key on the web, add its address so \
             gpg --card-edit, then fetch, can find it on a new computer.",
            theme,
        )
        .child(
            h_flex()
                .gap_3()
                .w_full()
                .child(field("Given name", &i.given_name).flex_1())
                .child(field("Family name", &i.surname).flex_1()),
        )
        .child(field("Login", &i.login))
        .child(field("Public key address", &i.url));
        if self.facts.is_some() && !self.has_admin_pin() {
            s = s.child(field("GnuPG admin PIN", &i.details_admin));
        }
        s
    }

    fn done_page(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let f = self.facts.clone().unwrap_or_default();
        let mut summary = section(
            "What was set up",
            "Items marked with a warning still use a factory value or weren't set.",
            theme,
        );
        for (h, t, w) in self.summary() {
            summary = summary.child(status_row(h, t, w, theme));
        }
        let mut recovery = section(
            "If a PIN gets blocked",
            "Wrong tries don't reset over time; only the right PIN resets the count.",
            theme,
        );
        for (h, t) in recovery_notes(&f) {
            recovery = recovery.child(
                v_flex()
                    .gap_0p5()
                    .child(div().text_sm().font_medium().child(h))
                    .child(para(t, theme)),
            );
        }
        v_flex()
            .gap_4()
            .child(summary)
            .child(recovery)
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("setup-copy")
                            .primary()
                            .icon(Icon::default().path("icons/copy.svg"))
                            .label("Copy summary")
                            .on_click(cx.listener(|this, _, _, cx| this.copy_summary(cx))),
                    )
                    .child(
                        Button::new("setup-again")
                            .label("Set up another key")
                            .on_click(cx.listener(|this, _, window, cx| this.restart(window, cx))),
                    )
                    .child(
                        Button::new("setup-advanced")
                            .ghost()
                            .label("Open advanced tools")
                            .on_click(cx.listener(|this, _, _, cx| this.show_advanced(cx))),
                    ),
            )
            .child(para(
                "The copied summary never contains your PINs. Store your PINs somewhere safe, \
                 such as a password manager.",
                theme,
            ))
    }

    fn nav_buttons(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy;
        let step = self.step;
        let can_start = step != Step::Welcome || (self.key_present(cx) && self.facts.is_some());
        let continue_label = match step {
            Step::Welcome => "Start",
            _ => "Save and continue",
        };
        h_flex()
            .gap_2()
            .justify_end()
            .when(!matches!(step, Step::Welcome), |row| {
                row.child(
                    Button::new("setup-back")
                        .ghost()
                        .label("Back")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                )
            })
            .when(!matches!(step, Step::Welcome), |row| {
                row.child(
                    Button::new("setup-skip")
                        .label("Skip this step")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.skip(window, cx))),
                )
            })
            .child(
                Button::new("setup-next")
                    .primary()
                    .label(continue_label)
                    .loading(busy)
                    .disabled(busy || !can_start)
                    .on_click(cx.listener(|this, _, window, cx| this.next(window, cx))),
            )
    }
}

impl Render for SetupViewModel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.step;
        let body = match step {
            Step::Welcome => self.welcome(cx),
            Step::Fido => self.fido_page(cx),
            Step::OpenPgp => self.pgp_page(cx),
            Step::Piv => self.piv_page(cx),
            Step::Details => self.details_page(cx),
            Step::Done => self.done_page(cx),
        };
        let error = self.error.clone();
        let nav = (step != Step::Done).then(|| self.nav_buttons(cx));
        let theme = cx.theme();
        let content = v_flex()
            .gap_6()
            .w_full()
            .max_w(px(760.))
            .when(!matches!(step, Step::Welcome | Step::Done), |c| {
                c.child(self.progress(theme))
            })
            .child(body)
            .when_some(error, |c, e| {
                c.child(
                    h_flex()
                        .gap_2()
                        .items_start()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(rgba(0xef44444d))
                        .bg(rgba(0xef44441a))
                        .child(
                            Icon::default()
                                .path("icons/circle-alert.svg")
                                .text_color(rgb(ERR)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .text_color(rgb(ERR))
                                .child(e),
                        )
                        .child(
                            Button::new("setup-copy-error")
                                .ghost()
                                .icon(Icon::default().path("icons/copy.svg"))
                                .label("Copy")
                                .on_click(cx.listener(|this, _, _, cx| this.copy_error(cx))),
                        ),
                )
            })
            .when_some(nav, |c, n| c.child(n));

        let subtitle = match step {
            Step::Welcome => "Get your key ready to use in a few minutes.",
            Step::Done => "Your key is ready.",
            _ => "Your entries stay on this computer only until they are written to the key.",
        };
        // Each step gets its own scroll position, so every page opens at the top.
        v_flex()
            .size_full()
            .child(PageView::build(step.title(), subtitle, content, theme))
            .overflow_y_scrollbar()
            .id(SharedString::from(format!(
                "setup-page-{step:?}-{}",
                self.run
            )))
    }
}
