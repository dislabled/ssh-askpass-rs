use super::confirm::ask_retry;
use crate::prompt::DialogResult;
use crate::security::disable_core_dumps;
use std::cell::RefCell;
use std::rc::Rc;
use zeroize::Zeroizing;

slint::slint! {
    #[edition = "1.19"]
    import { Button, CheckBox, LineEdit } from "std-widgets.slint";

    export component TextInputDialog inherits Window {
        in property <string> dialog-title;
        in property <string> prompt-text;
        in property <bool> secure;
        in property <string> checkbox-label;
        in property <bool> show-checkbox;
        in-out property <string> value;
        in-out property <bool> save-checked;
        callback ok();
        callback cancel();

        title: dialog-title;
        width: 380px;
        height: layout.preferred-height;
        forward-focus: input;

        layout := VerticalLayout {
            padding: 16px;
            spacing: 12px;

            Text {
                text: prompt-text;
                wrap: word-wrap;
            }

            input := LineEdit {
                input-type: secure ? password : text;
                text <=> value;
                height: 32px;
                accepted => { ok(); }
            }

            if show-checkbox : CheckBox {
                text: checkbox-label;
                checked <=> save-checked;
            }

            HorizontalLayout {
                alignment: end;
                spacing: 8px;

                Button {
                    text: "Cancel";
                    clicked => { cancel(); }
                }
                Button {
                    text: "OK";
                    primary: true;
                    clicked => { ok(); }
                }
            }
        }
    }
}

/// Prompt for a single line of text. `secure` picks a masked LineEdit
/// (passwords, PINs) over a plain one (usernames, OTP codes), and with it
/// the window title.
pub fn show(
    prompt: &str,
    secure: bool,
    identifier: Option<&str>,
    store: &dyn crate::store::SecretStore,
) -> DialogResult {
    disable_core_dumps();

    let dialog = TextInputDialog::new().unwrap();
    let title = if secure {
        "Enter SSH Credentials"
    } else {
        "SSH"
    };
    dialog.set_dialog_title(title.into());
    dialog.set_prompt_text(prompt.into());
    dialog.set_secure(secure);

    // Show the checkbox whenever there is an identifier
    let show_checkbox = identifier.is_some();
    dialog.set_show_checkbox(show_checkbox);
    if show_checkbox {
        let overwrite = identifier.is_some_and(|id| loop {
            match store.exists(id) {
                Ok(v) => break v,
                Err(e) => {
                    let msg = format!("Secret store is unavailable: {e}\nTry again?");
                    if !ask_retry(&msg) {
                        break false;
                    }
                }
            }
        });
        dialog.set_checkbox_label(
            if overwrite {
                "Overwrite stored password"
            } else {
                "Remember in keyring"
            }
            .into(),
        );
    }

    let accepted = Rc::new(RefCell::new(false));

    let accepted_ok = accepted.clone();
    let weak_ok = dialog.as_weak();
    dialog.on_ok(move || {
        *accepted_ok.borrow_mut() = true;
        if let Some(d) = weak_ok.upgrade() {
            let _ = d.hide();
        }
    });

    let weak_cancel = dialog.as_weak();
    dialog.on_cancel(move || {
        if let Some(d) = weak_cancel.upgrade() {
            let _ = d.hide();
        }
    });

    dialog.run().unwrap();

    if *accepted.borrow() {
        // Comes from Slint-managed memory which isn't zeroized from core.
        // s is moved into Zeroizing below and will be zeroed on drop.
        let s = dialog.get_value().to_string();
        let save_secret = show_checkbox && dialog.get_save_checked();
        drop(dialog);

        DialogResult::Accepted {
            secret: Zeroizing::new(s),
            save_secret,
        }
    } else {
        drop(dialog);
        DialogResult::Cancelled
    }
}
