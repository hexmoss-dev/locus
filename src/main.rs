mod app;
mod autostart;
#[cfg(test)]
mod bench;
mod config;
#[cfg(feature = "demo")]
mod demo;
mod format;
mod gpu;
mod i18n;
mod process_details;
mod procfs;
mod sampler;
mod settings;
mod state;
mod systemd;
#[cfg(test)]
mod test_fixtures;
mod ui;

use app::LocusApp;
use meridian_toolkit::{About, Program, ShortcutSection};
use settings::Settings;
use std::process::ExitCode;

fn main() -> ExitCode {
    #[expect(unsafe_code, reason = "setlocale is only reached through libc")]
    // SAFETY: first call in main before spawning any threads; enables localeconv() decimal points.
    unsafe {
        libc::setlocale(libc::LC_NUMERIC, c"".as_ptr());
    }

    #[cfg(feature = "demo")]
    let demo_mode = std::env::args().skip(1).any(|arg| arg == "--demo");
    #[cfg(feature = "demo")]
    let saved = if demo_mode {
        demo::settings()
    } else {
        Settings::load()
    };
    #[cfg(not(feature = "demo"))]
    let saved = Settings::load();
    let translators = tr!("translator-credits");
    let translators = if translators == "translator-credits" {
        String::new()
    } else {
        translators
    };

    let about = About::default()
        .icon(config::APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .website("https://github.com/hexmoss-dev/locus")
        .issues("https://github.com/hexmoss-dev/locus/issues")
        .license("GPL-3.0-or-later")
        .copyright("© sachesi")
        .comments(tr!("about-summary"))
        .translators(translators);

    let shortcuts = vec![ShortcutSection {
        title: tr!("shortcuts-navigation"),
        shortcuts: vec![
            (tr!("shortcuts-switch-pages"), vec!["<Alt>1..5".to_owned()]),
            (
                tr!("shortcuts-search-processes-or-services"),
                vec!["<Control>f".to_owned()],
            ),
            (tr!("preferences"), vec!["<Control>comma".to_owned()]),
        ],
    }];

    Program::new(config::APP_ID)
        .name(tr!("window-title"))
        .size(saved.window_width, saved.window_height)
        .min_size(360, 294)
        .maximized(saved.window_maximized)
        .about(about)
        .shortcuts(shortcuts)
        .run(move |sender| {
            #[cfg(feature = "demo")]
            if demo_mode {
                return LocusApp::new_demo(sender, saved);
            }
            LocusApp::new(sender, saved)
        })
}
