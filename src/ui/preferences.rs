//! Preferences dialog built with `settings_dialog`.

use crate::settings::{GraphRange, Settings};
use crate::state::Message;
use gettextrs::gettext;
use meridian_toolkit::{View, combo_row, section, settings_dialog, switch_row};

const INTERVALS: [u32; 4] = [1, 2, 5, 10];

pub fn dialog(settings: &Settings) -> View<Message> {
    let interval_labels: Vec<String> = INTERVALS
        .iter()
        .map(|s| format!("{s} {}", gettext("s")))
        .collect();
    let res_idx = INTERVALS
        .iter()
        .position(|&v| v == settings.resources_interval)
        .unwrap_or(1);
    let proc_idx = INTERVALS
        .iter()
        .position(|&v| v == settings.processes_interval)
        .unwrap_or(1);

    let range_labels = vec![
        gettext("1 minute"),
        gettext("2 minutes"),
        gettext("5 minutes"),
    ];
    let range_idx = match settings.graph_range {
        GraphRange::OneMinute => 0,
        GraphRange::TwoMinutes => 1,
        GraphRange::FiveMinutes => 2,
    };

    let sampling = section(gettext("Sampling")).rows([
        View::from(
            combo_row(
                gettext("Performance Interval"),
                &interval_labels,
                res_idx,
                |idx| Message::SetResourcesInterval(INTERVALS.get(idx).copied().unwrap_or(2)),
            )
            .subtitle(gettext("Seconds between updates on performance pages")),
        ),
        View::from(
            combo_row(
                gettext("Processes Interval"),
                &interval_labels,
                proc_idx,
                |idx| Message::SetProcessesInterval(INTERVALS.get(idx).copied().unwrap_or(2)),
            )
            .subtitle(gettext("Seconds between updates on the Processes page")),
        ),
        View::from(combo_row(
            gettext("Graph History"),
            &range_labels,
            range_idx,
            |idx| {
                Message::SetGraphRange(match idx {
                    1 => GraphRange::TwoMinutes,
                    2 => GraphRange::FiveMinutes,
                    _ => GraphRange::OneMinute,
                })
            },
        )),
    ]);

    let display = section(gettext("Display")).rows([
        View::from(
            switch_row(
                gettext("Binary Units"),
                settings.binary_units,
                Message::SetBinaryUnits(!settings.binary_units),
            )
            .subtitle(gettext(
                "Count sizes in 1024s (KiB, MiB, GiB) instead of 1000s",
            )),
        ),
        View::from(
            switch_row(
                gettext("All Users' Processes"),
                settings.show_all_processes,
                Message::SetShowAllProcesses(!settings.show_all_processes),
            )
            .subtitle(gettext("Show processes owned by every user on the system")),
        ),
    ]);

    settings_dialog(gettext("Preferences"), Message::ClosePreferences)
        .page(gettext("General"), [sampling, display])
        .into()
}
