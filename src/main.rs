mod app;
mod autostart;
#[cfg(test)]
mod bench;
mod config;
mod format;
mod gpu;
mod process_details;
mod procfs;
mod sampler;
mod settings;
mod state;
mod systemd;
mod ui;

use app::LocusApp;
use gettextrs::gettext;
use meridian_toolkit::{About, Program, ShortcutSection};
use settings::Settings;
use std::process::ExitCode;

fn main() -> ExitCode {
    // SAFETY: first call in main before spawning any threads.
    unsafe { gettextrs::setlocale(gettextrs::LocaleCategory::LcAll, "") };
    gettextrs::bindtextdomain(config::GETTEXT_PACKAGE, config::LOCALEDIR).ok();
    gettextrs::bind_textdomain_codeset(config::GETTEXT_PACKAGE, "UTF-8").ok();
    gettextrs::textdomain(config::GETTEXT_PACKAGE).ok();

    let saved = Settings::load();
    let translators = gettext("translator-credits");
    let translators = if translators == "translator-credits" {
        String::new()
    } else {
        translators
    };

    let about = About::default()
        .icon(config::APP_ID)
        .name("Locus")
        .version(env!("CARGO_PKG_VERSION"))
        .developer("sachesi")
        .website("https://github.com/sachesi/locus")
        .issues("https://github.com/sachesi/locus/issues")
        .license("GPL-3.0-or-later")
        .copyright("© sachesi")
        .comments(gettext("Watch resources and end processes"))
        .translators(translators);

    let shortcuts = vec![
        ShortcutSection {
            title: gettext("Navigation"),
            shortcuts: vec![
                (gettext("Switch pages"), vec!["<Alt>1..5".to_owned()]),
                (
                    gettext("Search processes or services"),
                    vec!["<Control>f".to_owned()],
                ),
                (gettext("Preferences"), vec!["<Control>comma".to_owned()]),
            ],
        },
        ShortcutSection {
            title: gettext("Panels"),
            shortcuts: vec![
                (gettext("Toggle sidebar"), vec!["F9".to_owned()]),
                (gettext("Toggle details pane"), vec!["F8".to_owned()]),
            ],
        },
    ];

    Program::new(config::APP_ID)
        .name("Locus")
        .size(saved.window_width, saved.window_height)
        .min_size(360, 294)
        .maximized(saved.window_maximized)
        .about(about)
        .shortcuts(shortcuts)
        .run(move |sender| LocusApp::new(sender, saved))
}
