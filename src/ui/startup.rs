//! Startup page: session autostart entries, boot duration breakdown, slowest boot
//! services, and an Add App dialog backed by `meridian_desktop::apps::all()`.

use crate::autostart;
use crate::format;
use crate::state::{AddAppEntry, Message};
use crate::systemd::BootTimes;
use crate::ui::widgets::{app_icon, stat_card};
use gettextrs::gettext;
use meridian_toolkit::{
    Align, Font, Insets, Page, Section, View, WidgetInput, WidgetLayout, WidgetLook, button,
    column, dialog, empty_state, icon_button, label, lazy_list, list_row, row, search_entry,
    section, sections, style::DIM, switch_row, wrap_box,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

pub struct StartupProps<'a> {
    pub entries: &'a [autostart::Entry],
    pub start_times: &'a HashMap<String, Duration>,
    pub boot: Option<&'a BootTimes>,
    pub slowest: &'a [(String, Duration)],
}

pub fn page(props: StartupProps<'_>) -> Page<Message> {
    let subtitle = props
        .boot
        .map(|b| {
            format!(
                "{}: {}",
                gettext("Last boot"),
                format::seconds(b.total().as_secs_f64())
            )
        })
        .unwrap_or_else(|| gettext("Session autostart apps"));

    let add_btn = button(gettext("Add App…"))
        .suggested()
        .on_press(Message::OpenAddAppDialog);

    let mut page_sections: Vec<Section<Message>> = Vec::new();

    if let Some(boot) = props.boot {
        let mut cards = Vec::new();
        if !boot.firmware.is_zero() {
            cards.push(stat_card(
                gettext("Firmware"),
                format::seconds(boot.firmware.as_secs_f64()),
                false,
            ));
        }
        if !boot.loader.is_zero() {
            cards.push(stat_card(
                gettext("Loader"),
                format::seconds(boot.loader.as_secs_f64()),
                false,
            ));
        }
        if !boot.kernel.is_zero() {
            cards.push(stat_card(
                gettext("Kernel"),
                format::seconds(boot.kernel.as_secs_f64()),
                false,
            ));
        }
        if !boot.system.is_zero() {
            cards.push(stat_card(
                gettext("System"),
                format::seconds(boot.system.as_secs_f64()),
                false,
            ));
        }
        if !boot.session.is_zero() {
            cards.push(stat_card(
                gettext("Session"),
                format::seconds(boot.session.as_secs_f64()),
                false,
            ));
        }
        if !cards.is_empty() {
            let grid = wrap_box(cards)
                .grid_spacing(10.0, 10.0)
                .item_width(130.0, 220.0);
            page_sections.push(section(gettext("Boot Time")).content(grid));
        }
    }

    if props.entries.is_empty() {
        page_sections.push(section("").content(
            empty_state("media-playback-start-symbolic", gettext("No Startup Apps")).description(
                gettext("Apps added here start automatically with your session"),
            ),
        ));
    } else {
        let rows: Vec<View<Message>> = props
            .entries
            .iter()
            .map(|entry| {
                let entry_for_toggle = entry.clone();
                let mut sub_parts = Vec::new();
                if let Some(dur) = props.start_times.get(&entry.id) {
                    sub_parts.push(format::seconds(dur.as_secs_f64()));
                }
                if entry.in_system_folder {
                    sub_parts.push(gettext("System"));
                }
                let mut sw = switch_row(
                    entry.name.clone(),
                    entry.enabled,
                    Message::ToggleStartupEntry(entry_for_toggle, !entry.enabled),
                );
                if !sub_parts.is_empty() {
                    sw = sw.subtitle(sub_parts.join(" · "));
                }
                let icon_view = app_icon::<Message>(entry.icon.as_deref(), 28.0).margin(Insets {
                    left: 12.0,
                    ..Insets::default()
                });
                if entry.in_user_folder && !entry.in_system_folder {
                    let remove_btn = icon_button("user-trash-symbolic", gettext("Remove"))
                        .on_press(Message::AskRemoveStartup(entry.clone()));
                    row![icon_view, View::from(sw).expand_width(), remove_btn]
                        .spacing(6.0)
                        .align(Align::Fill, Align::Center)
                        .padding(Insets {
                            right: 8.0,
                            ..Insets::default()
                        })
                        .into()
                } else {
                    row![icon_view, View::from(sw).expand_width()]
                        .spacing(6.0)
                        .align(Align::Fill, Align::Center)
                        .into()
                }
            })
            .collect();
        page_sections.push(section(gettext("Startup Apps")).rows(rows));
    }

    if !props.slowest.is_empty() {
        let rows: Vec<View<Message>> = props
            .slowest
            .iter()
            .map(|(unit, dur)| {
                list_row(unit.trim_end_matches(".service"))
                    .suffix(
                        label(format::seconds(dur.as_secs_f64()))
                            .font(Font::BODY.tabular())
                            .opacity(DIM),
                    )
                    .into()
            })
            .collect();
        page_sections.push(section(gettext("Slowest Boot Services")).rows(rows));
    }

    Page::scrolled(sections(page_sections))
        .key("startup")
        .title(gettext("Startup"))
        .subtitle(subtitle)
        .action(add_btn)
}

/// Modal dialog listing installed desktop apps to add to session autostart.
pub fn add_app_dialog(apps: &[AddAppEntry], query: &str) -> View<Message> {
    let needle = query.trim().to_lowercase();
    let filtered: Rc<[AddAppEntry]> = Rc::from(
        apps.iter()
            .filter(|a| {
                needle.is_empty()
                    || a.name.to_lowercase().contains(&needle)
                    || a.comment.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect::<Vec<_>>(),
    );

    let field = search_entry(
        query,
        gettext("Search installed apps…"),
        Message::AddAppSearchChanged,
    )
    .autofocus();

    let list_view: View<Message> = if filtered.is_empty() {
        empty_state("system-search-symbolic", gettext("No Matching Apps"))
            .min_size(0.0, 220.0)
            .into()
    } else {
        let count = filtered.len();
        let items = Rc::clone(&filtered);
        lazy_list(count, 54.0, move |idx| -> View<Message> {
            let Some(app) = items.get(idx) else {
                return label("").into();
            };
            let mut r = list_row(app.name.clone())
                .prefix(app_icon::<Message>(app.icon.as_deref(), 28.0))
                .on_press(Message::AddStartupApp(app.desktop_id.clone()));
            if !app.comment.is_empty() {
                r = r.subtitle(app.comment.clone());
            }
            r.into()
        })
        .min_size(0.0, 320.0)
        .into()
    };

    let body = column![field, list_view]
        .spacing(12.0)
        .padding(Insets::all(16.0));

    dialog(gettext("Add Startup App"), Message::CloseAddAppDialog, body)
        .width(440.0)
        .into()
}
