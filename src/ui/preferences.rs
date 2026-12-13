//! Preferences dialog built with `settings_dialog`.

use crate::settings::{GraphRange, Settings};
use crate::state::Message;
use crate::tr;
use meridian_toolkit::{View, combo_row, section, settings_dialog, switch_row};

const INTERVALS: [u32; 4] = [1, 2, 5, 10];

pub fn dialog(settings: &Settings) -> View<Message> {
    let interval_labels: Vec<String> = INTERVALS
        .iter()
        .map(|s| tr!("unit-seconds", value = s))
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
        tr!("range-1-minute"),
        tr!("range-2-minutes"),
        tr!("range-5-minutes"),
    ];
    let range_idx = match settings.graph_range {
        GraphRange::OneMinute => 0,
        GraphRange::TwoMinutes => 1,
        GraphRange::FiveMinutes => 2,
    };

    let sampling = section(tr!("prefs-sampling")).rows([
        View::from(
            combo_row(
                tr!("prefs-performance-interval"),
                &interval_labels,
                res_idx,
                |idx| Message::SetResourcesInterval(INTERVALS.get(idx).copied().unwrap_or(2)),
            )
            .subtitle(tr!("prefs-performance-interval-desc")),
        ),
        View::from(
            combo_row(
                tr!("prefs-processes-interval"),
                &interval_labels,
                proc_idx,
                |idx| Message::SetProcessesInterval(INTERVALS.get(idx).copied().unwrap_or(2)),
            )
            .subtitle(tr!("prefs-processes-interval-desc")),
        ),
        View::from(combo_row(
            tr!("prefs-graph-history"),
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

    let display = section(tr!("prefs-display")).rows([
        View::from(
            switch_row(
                tr!("prefs-binary-units"),
                settings.binary_units,
                Message::SetBinaryUnits(!settings.binary_units),
            )
            .subtitle(tr!("prefs-binary-units-desc")),
        ),
        View::from(
            switch_row(
                tr!("prefs-all-users"),
                settings.show_all_processes,
                Message::SetShowAllProcesses(!settings.show_all_processes),
            )
            .subtitle(tr!("prefs-all-users-desc")),
        ),
    ]);

    settings_dialog(tr!("preferences"), Message::ClosePreferences)
        .page(tr!("prefs-general"), [sampling, display])
        .into()
}
