use relm4::adw::prelude::*;
use relm4::typed_view::list::RelmListItem;
use relm4::{RelmWidgetExt, gtk};

/// One in-chat search hit.
pub struct SearchResultRow {
    pub message_id: i64,
    pub author: String,
    pub date: String,
    pub text: String,
}

pub struct SearchResultWidgets {
    author: gtk::Label,
    date: gtk::Label,
    text: gtk::Label,
}

impl RelmListItem for SearchResultRow {
    type Root = gtk::Box;
    type Widgets = SearchResultWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, SearchResultWidgets) {
        relm4::view! {
            root = gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 4,
                set_margin_all: 8,

                gtk::Box {
                    set_spacing: 8,

                    #[name = "author"]
                    gtk::Label {
                        add_css_class: "heading",
                        set_xalign: 0.0,
                        set_hexpand: true,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                    },

                    #[name = "date"]
                    gtk::Label {
                        add_css_class: "caption",
                        add_css_class: "dim-label",
                        add_css_class: "numeric",
                    },
                },

                #[name = "text"]
                gtk::Label {
                    add_css_class: "dim-label",
                    set_xalign: 0.0,
                    set_wrap: true,
                    set_lines: 2,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                },
            }
        }

        (root, SearchResultWidgets { author, date, text })
    }

    fn bind(&mut self, widgets: &mut SearchResultWidgets, _root: &mut gtk::Box) {
        widgets.author.set_label(&self.author);
        widgets.date.set_label(&self.date);
        widgets.text.set_label(&self.text);
    }
}
