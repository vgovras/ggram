//! Selection mode of a chat: the bar that replaces the header, and the "Select" message menu entry.

use gettextrs::{gettext, ngettext};
use std::collections::HashSet;

use relm4::adw::prelude::*;
use relm4::{Component, ComponentParts, ComponentSender, adw, gtk};

use crate::libs::widgets::MenuEntry;

/// What the bar shows and enables for the picked messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub count: usize,
    /// Not empty, and every picked message may be forwarded.
    pub can_forward: bool,
    pub can_copy: bool,
}

pub fn menu_entry(message_id: i64) -> MenuEntry {
    MenuEntry {
        label: gettext("Select"),
        action: "msg.select",
        target: Some(message_id),
        custom: None,
    }
}

/// Picks or unpicks a message; `true` when it is picked now.
pub fn toggle(picked: &mut HashSet<i64>, message_id: i64) -> bool {
    if picked.remove(&message_id) {
        false
    } else {
        picked.insert(message_id);
        true
    }
}

/// The copied text of the picked messages, in order; media without a caption adds nothing.
pub fn join_texts<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    texts
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[derive(Debug)]
pub enum SelectionMsg {
    /// `None` hides the bar.
    Set(Option<Summary>),
}

#[derive(Debug)]
pub enum SelectionOutput {
    Cancel,
    Forward,
    Copy,
    Delete,
}

pub struct SelectionBar {
    summary: Option<Summary>,
}

impl SelectionBar {
    fn title(&self) -> String {
        let count = self.summary.map_or(0, |summary| summary.count);
        ngettext("{count} Selected", "{count} Selected", count as u32)
            .replace("{count}", &count.to_string())
    }

    fn has_picks(&self) -> bool {
        self.summary.is_some_and(|summary| summary.count > 0)
    }
}

#[relm4::component(pub)]
impl Component for SelectionBar {
    type Init = ();
    type Input = SelectionMsg;
    type Output = SelectionOutput;
    type CommandOutput = ();

    view! {
        adw::HeaderBar {
            set_show_title: false,
            #[watch]
            set_visible: model.summary.is_some(),

            pack_start = &gtk::Button {
                set_icon_name: "ggram-close-symbolic",
                set_tooltip_text: Some(&gettext("Cancel")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Cancel"))],
                connect_clicked[sender] => move |_| {
                    let _ = sender.output(SelectionOutput::Cancel);
                },
            },

            #[wrap(Some)]
            set_title_widget = &gtk::Label {
                add_css_class: "heading",
                #[watch]
                set_label: &model.title(),
            },

            // Packed from the end: the first button added sits furthest right.
            pack_end = &gtk::Button {
                set_icon_name: "ggram-delete-symbolic",
                set_tooltip_text: Some(&gettext("Delete")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Delete"))],
                #[watch]
                set_sensitive: model.has_picks(),
                connect_clicked[sender] => move |_| {
                    let _ = sender.output(SelectionOutput::Delete);
                },
            },

            pack_end = &gtk::Button {
                set_icon_name: "ggram-copy-symbolic",
                set_tooltip_text: Some(&gettext("Copy")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Copy"))],
                #[watch]
                set_sensitive: model.summary.is_some_and(|summary| summary.can_copy),
                connect_clicked[sender] => move |_| {
                    let _ = sender.output(SelectionOutput::Copy);
                },
            },

            pack_end = &gtk::Button {
                set_icon_name: "ggram-forward-symbolic",
                set_tooltip_text: Some(&gettext("Forward")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Forward"))],
                #[watch]
                set_sensitive: model.summary.is_some_and(|summary| summary.can_forward),
                connect_clicked[sender] => move |_| {
                    let _ = sender.output(SelectionOutput::Forward);
                },
            },
        }
    }

    fn init(_init: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let model = SelectionBar { summary: None };
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: SelectionMsg, _sender: ComponentSender<Self>, _root: &Self::Root) {
        match msg {
            SelectionMsg::Set(summary) => self.summary = summary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_a_message_twice_unpicks_it() {
        let mut picked = HashSet::new();
        assert!(toggle(&mut picked, 7));
        assert!(picked.contains(&7));
        assert!(!toggle(&mut picked, 7));
        assert!(picked.is_empty());
    }

    #[test]
    fn joins_non_empty_texts_with_blank_lines() {
        assert_eq!(join_texts(["one", "", "two"]), "one\n\ntwo");
        assert_eq!(join_texts(std::iter::empty()), "");
    }
}
