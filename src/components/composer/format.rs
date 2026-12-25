use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::gio;
use relm4::{adw, gtk};
use tdlib_rs::enums::TextEntityType;

use super::rich_text::RichText;

struct Command {
    action: &'static str,
    label: fn() -> String,
    accel: &'static str,
    run: fn(&gtk::TextView, &RichText),
}

/// The keys are those of Telegram for macOS. Each group is a section of the menu.
const COMMANDS: &[&[Command]] = &[
    &[
        Command {
            action: "bold",
            label: || gettext("Bold"),
            accel: "<Control>b",
            run: |_, text| text.toggle(&TextEntityType::Bold),
        },
        Command {
            action: "italic",
            label: || gettext("Italic"),
            accel: "<Control>i",
            run: |_, text| text.toggle(&TextEntityType::Italic),
        },
        Command {
            action: "underline",
            label: || gettext("Underline"),
            accel: "<Control><Shift>u",
            run: |_, text| text.toggle(&TextEntityType::Underline),
        },
        Command {
            action: "strikethrough",
            label: || gettext("Strikethrough"),
            accel: "<Control><Shift>x",
            run: |_, text| text.toggle(&TextEntityType::Strikethrough),
        },
        Command {
            action: "quote",
            label: || gettext("Quote"),
            accel: "<Control><Shift>i",
            run: |_, text| text.toggle(&TextEntityType::BlockQuote),
        },
        Command {
            action: "monospace",
            label: || gettext("Monospace"),
            accel: "<Control><Shift>k",
            run: |_, text| text.toggle(&TextEntityType::Code),
        },
        Command {
            action: "spoiler",
            label: || gettext("Spoiler"),
            accel: "<Control><Shift>p",
            run: |_, text| text.toggle(&TextEntityType::Spoiler),
        },
    ],
    &[Command {
        action: "link",
        label: || gettext("Link…"),
        accel: "<Control>u",
        run: edit_link,
    }],
    &[Command {
        action: "clear",
        label: || gettext("Clear Formatting"),
        accel: "<Control>backslash",
        run: |_, text| text.clear_formatting(),
    }],
];

/// Adds the formatting shortcuts and the "Formatting" context menu to the composer's text.
pub fn install(view: &gtk::TextView, text: &RichText) {
    let actions = gio::SimpleActionGroup::new();
    let shortcuts = gtk::ShortcutController::new();
    // Some of the keys mean something else to a text view or an input method.
    shortcuts.set_propagation_phase(gtk::PropagationPhase::Capture);
    let formatting = gio::Menu::new();

    for commands in COMMANDS {
        let section = gio::Menu::new();
        for command in *commands {
            let action = gio::SimpleAction::new(command.action, None);
            let (view, text) = (view.downgrade(), text.clone());
            action.connect_activate(move |_, _| {
                if let Some(view) = view.upgrade() {
                    (command.run)(&view, &text);
                }
            });
            actions.add_action(&action);

            let name = format!("format.{}", command.action);
            shortcuts.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(command.accel),
                Some(gtk::NamedAction::new(&name)),
            ));
            let item = gio::MenuItem::new(Some(&(command.label)()), Some(&name));
            item.set_attribute_value("accel", Some(&command.accel.to_variant()));
            section.append_item(&item);
        }
        formatting.append_section(None, &section);
    }

    view.insert_action_group("format", Some(&actions));
    view.add_controller(shortcuts);
    let menu = gio::Menu::new();
    menu.append_submenu(Some(&gettext("Formatting")), &formatting);
    view.set_extra_menu(Some(&menu));
}

/// Title and accelerator of each command, for the shortcuts dialog.
pub fn shortcuts() -> impl Iterator<Item = (String, &'static str)> {
    let commands = COMMANDS.iter().copied().flatten();
    commands.map(|command| ((command.label)().replace('…', ""), command.accel))
}

fn edit_link(view: &gtk::TextView, text: &RichText) {
    let target = text.link_target();
    let label = adw::EntryRow::builder()
        .title(gettext("Text"))
        .text(&target.text)
        .activates_default(true)
        .build();
    let link = adw::EntryRow::builder()
        .title(gettext("Link"))
        .text(target.url.as_deref().unwrap_or_default())
        .input_purpose(gtk::InputPurpose::Url)
        .activates_default(true)
        .build();
    let rows = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    rows.append(&label);
    rows.append(&link);

    let heading = if target.url.is_some() {
        gettext("Edit Link")
    } else {
        gettext("Create Link")
    };
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .extra_child(&rows)
        .default_response("save")
        .close_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    if target.url.is_some() {
        dialog.add_response("remove", &gettext("Remove"));
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    }
    dialog.add_response("save", &gettext("Save"));
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("save", target.url.is_some());
    let weak = dialog.downgrade();
    link.connect_changed(move |link| {
        if let Some(dialog) = weak.upgrade() {
            dialog.set_response_enabled("save", !link.text().trim().is_empty());
        }
    });

    let (text, link_row) = (text.clone(), link.clone());
    dialog.connect_response(None, move |_, response| match response {
        "save" => {
            let url = link_row.text().trim().to_owned();
            let label = label.text();
            let label = if label.trim().is_empty() {
                url.as_str()
            } else {
                label.as_str()
            };
            text.set_link(&target, label, Some(with_scheme(&url)));
        }
        "remove" => text.set_link(&target, &target.text, None),
        _ => {}
    });
    dialog.set_focus(Some(&link));
    dialog.present(Some(view));
}

fn with_scheme(url: &str) -> String {
    if url.contains(':') {
        url.to_owned()
    } else {
        format!("https://{url}")
    }
}
